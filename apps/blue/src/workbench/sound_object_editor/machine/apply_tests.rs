//! The Apply to Audio control against a pass with no engine behind it.
use super::{MachineTextField, SoundObjectEditor};
use crate::{
    engine::{MachineApplyStatus as Status, Player},
    project::Command,
    test_support::{machine_project, open_score},
    workbench::{Playback, Workbench},
};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::dock::DockPlacement, px,
};

struct Editor {
    _dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    view: VisualTestContext,
    player: Entity<Player>,
}

impl Editor {
    fn open(cx: &mut TestAppContext, xml: &str) -> Self {
        let (dir, shell, mut view) = open_score(cx, xml, true);
        view.update(|window, cx| {
            window.activate_window();
            let area = shell.read(cx).area.clone();
            area.update(cx, |area, cx| {
                area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
            });
        });
        view.run_until_parked();
        let player = view.update(|_, cx| shell.read(cx).player.clone());
        let mut editor = Self {
            _dir: dir,
            shell,
            view,
            player,
        };
        editor.click("timeline-block-0-0-0");
        editor
    }

    fn shows(&mut self, selector: &'static str) -> bool {
        self.view.debug_bounds(selector).is_some()
    }

    fn click(&mut self, selector: &'static str) {
        let target = self
            .view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"));
        self.view
            .simulate_click(target.center(), Modifiers::default());
        self.view.run_until_parked();
    }

    fn start_pass(&mut self) {
        let (shell, player) = (self.shell.clone(), self.player.clone());
        self.view.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("Machine project");
            };
            let document = project.read(cx).history().unwrap().document().clone();
            player.update(cx, |player, cx| {
                player.enable_apply_test(&document);
                cx.notify();
            });
        });
        self.view.run_until_parked();
    }

    fn reply(&mut self, report: &str) -> Option<String> {
        let player = self.player.clone();
        let sent = self.view.update(|_, cx| {
            player.update(cx, |player, cx| {
                cx.notify();
                player.reply_test_machine(report)
            })
        });
        self.view.run_until_parked();
        sent
    }

    fn object_editor(&mut self) -> Entity<SoundObjectEditor> {
        let shell = self.shell.clone();
        self.view
            .update(|_, cx| shell.read(cx).score_panel().unwrap().sound_object.clone())
    }

    fn status(&mut self) -> Option<Status> {
        let editor = self.object_editor();
        self.view
            .update(|_, cx| editor.read(cx).machine_apply_status(cx))
    }

    fn draft(&mut self, frequency: &str) {
        let editor = self.object_editor();
        self.view.update(|window, cx| {
            let state = editor.read(cx).machine.as_ref().unwrap();
            let input = state.field(MachineTextField::InstrumentText).input.clone();
            let text = state
                .binding
                .sound
                .instrument_text
                .replace("440", frequency);
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        });
        self.view.run_until_parked();
    }

    fn field_text(&mut self, key: MachineTextField, value: &str) {
        let editor = self.object_editor();
        self.view.update(|window, cx| {
            let input = editor
                .read(cx)
                .machine
                .as_ref()
                .unwrap()
                .field(key)
                .input
                .clone();
            input.update(cx, |input, cx| {
                input.set_value(value.to_owned(), window, cx)
            });
        });
        self.view.run_until_parked();
    }

    fn body(&mut self) -> String {
        let editor = self.object_editor();
        self.view.update(|_, cx| {
            editor
                .read(cx)
                .machine
                .as_ref()
                .unwrap()
                .field(MachineTextField::InstrumentText)
                .input
                .read(cx)
                .text()
                .to_string()
        })
    }

    fn discard_draft(&mut self) {
        let editor = self.object_editor();
        self.view
            .update(|window, cx| editor.update(cx, |view, cx| view.discard(window, cx)));
        self.view.run_until_parked();
    }

    fn dirty(&mut self) -> bool {
        let editor = self.object_editor();
        self.view.update(|_, cx| editor.read(cx).machine_dirty(cx))
    }

    fn undo(&mut self) {
        let shell = self.shell.clone();
        self.view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.run_project_command(Command::Undo, window, cx)
            })
        });
        self.view.run_until_parked();
    }
}

#[gpui::test]
fn apply_to_audio_commits_the_draft_and_follows_the_pass(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project());
    // Without a running pass the button is absent and keeps the draft.
    editor.draft("660");
    assert_eq!(editor.status(), Some(Status::Unavailable));
    assert!(!editor.shows("machine-apply-audio"));
    assert!(editor.dirty());
    editor.discard_draft();

    editor.start_pass();
    assert_eq!(editor.status(), Some(Status::Current));
    assert!(!editor.shows("machine-apply-audio"));
    editor.draft("660");
    editor.click("machine-apply-audio");
    assert!(!editor.dirty());
    assert_eq!(editor.status(), Some(Status::Applying));
    let sent = editor.reply("RESULT 0").unwrap();
    assert!(sent.contains("660"), "{sent}");
    assert_eq!(editor.status(), Some(Status::Applied));
    assert!(!editor.shows("machine-apply-audio"));

    editor.undo();
    assert_eq!(editor.status(), Some(Status::Pending));

    // The keyboard presses it as the pointer does.
    let button = editor.object_editor();
    editor.view.update(|window, cx| {
        let focus = button.read(cx).apply_audio_focus.clone();
        focus.focus(window, cx);
    });
    editor.view.simulate_keystrokes("enter");
    editor.view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    editor.view.run_until_parked();
    assert_eq!(editor.status(), Some(Status::Applying));
    let sent = editor.reply("RESULT 0").unwrap();
    assert!(sent.contains("440"), "{sent}");
}

#[gpui::test]
fn an_apply_message_can_be_dismissed_and_shown_again(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project());
    editor.start_pass();
    editor.draft("660");
    editor.click("machine-apply-audio");
    editor.reply("REJECTED").unwrap();
    assert!(matches!(editor.status(), Some(Status::Failed(_))));
    assert!(editor.shows("machine-audio-message"));
    assert!(!editor.shows("machine-audio-show"));

    editor.click("machine-audio-dismiss");
    assert!(!editor.shows("machine-audio-message"));
    editor.click("machine-audio-show");
    assert!(editor.shows("machine-audio-message"));
    editor.click("machine-audio-dismiss");

    // The next attempt's message is shown, even when it says the same.
    editor.click("machine-apply-audio");
    editor.reply("REJECTED").unwrap();
    assert!(editor.shows("machine-audio-message"));
}

#[gpui::test]
fn a_score_only_machine_has_no_apply_to_audio(cx: &mut TestAppContext) {
    let xml = machine_project().replace(
        "<outputMode>AUDIO</outputMode>",
        "<outputMode>SCORE</outputMode>",
    );
    let mut editor = Editor::open(cx, &xml);
    assert!(editor.shows("machine-editor"));
    assert!(!editor.shows("machine-apply-audio"));
}

#[gpui::test]
fn machine_apply_separates_a_new_draft_from_the_previous_request(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project());
    editor.start_pass();
    let original = editor.body();
    editor.draft("660");
    let submitted = editor.body();
    assert!(editor.shows("machine-audio-modified"));
    assert!(editor.reply("RESULT 0").is_none());
    editor.click("machine-apply-audio");
    assert!(editor.shows("machine-audio-applying"));
    editor.field_text(MachineTextField::InstrumentText, &original);
    assert!(!editor.shows("machine-audio-applying"));
    assert!(!editor.shows("machine-audio-modified"));
    assert!(!editor.shows("machine-apply-audio"));
    let latest = original.replace("440", "880");
    editor.field_text(MachineTextField::InstrumentText, &latest);
    assert_eq!(editor.status(), Some(Status::PendingBusy));
    assert!(editor.shows("machine-audio-modified"));
    editor.click("machine-apply-audio");
    assert!(editor.dirty());
    let sent = editor.reply("RESULT 0").unwrap();
    assert!(sent.contains("660"));
    assert_eq!(editor.status(), Some(Status::Pending));
    assert_eq!(editor.body(), latest);
    assert!(editor.reply("RESULT 0").is_none());
    editor.field_text(MachineTextField::InstrumentText, &submitted);
    assert_eq!(editor.status(), Some(Status::Applied));
    assert!(!editor.shows("machine-apply-audio"));
    editor.undo();
    assert!(editor.shows("machine-audio-modified"));
    editor.field_text(MachineTextField::InstrumentText, &submitted);
    assert_eq!(editor.status(), Some(Status::Applied));
    assert!(!editor.shows("machine-apply-audio"));
    assert!(!editor.shows("machine-audio-modified"));
    assert!(editor.dirty());
}

#[gpui::test]
fn machine_apply_failure_applies_only_to_the_rejected_text(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project());
    editor.start_pass();
    let original = editor.body();
    editor.draft("660");
    let submitted = editor.body();
    editor.click("machine-apply-audio");
    editor.field_text(MachineTextField::InstrumentText, "invalid draft");
    editor.reply("REJECTED").unwrap();
    assert_eq!(editor.status(), Some(Status::Pending));
    assert!(!editor.shows("machine-audio-message"));
    editor.field_text(MachineTextField::InstrumentText, &submitted);
    assert!(editor.shows("machine-audio-failed"));
    editor.click("machine-audio-dismiss");
    assert!(editor.shows("machine-audio-failed"));
    editor.field_text(MachineTextField::InstrumentText, &original);
    assert_eq!(editor.status(), Some(Status::Current));
    assert!(!editor.shows("machine-apply-audio"));
    assert!(!editor.shows("machine-audio-failed"));
    assert!(editor.reply("RESULT 0").is_none());
}

#[gpui::test]
fn machine_apply_both_tracks_shared_code_but_not_notes_or_comments(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project().replace(">AUDIO<", ">BOTH<"));
    editor.start_pass();
    editor.field_text(MachineTextField::Comment, "remember");
    editor.field_text(MachineTextField::NoteText, "i<MACHINE_ID> 0 1");
    assert_eq!(editor.status(), Some(Status::Current));
    assert!(!editor.shows("machine-apply-audio"));
    editor.discard_draft();
    editor.field_text(MachineTextField::GlobalOrc, "giExtra = 1");
    assert_eq!(editor.status(), Some(Status::Pending));
    editor.click("machine-apply-audio");
    assert!(editor.shows("machine-audio-next-play"));
    assert!(!editor.shows("machine-apply-audio"));
    assert!(editor.reply("RESULT 0").is_none());
}

#[gpui::test]
fn machine_apply_ignores_private_opcode_comments_and_reverted_code(cx: &mut TestAppContext) {
    let xml = machine_project().replace(
        "</instrument>\n        <scoreGeneration",
        r#"<opcodeList><udo><style>CLASSIC</style><opcodeName>LocalGain</opcodeName><outTypes>k</outTypes>
              <inTypes>k</inTypes><codeBody>kIn xin
xout kIn</codeBody><comments/></udo></opcodeList></instrument>
          <scoreGeneration"#,
    );
    let mut editor = Editor::open(cx, &xml);
    editor.start_pass();
    editor.click("machine-tab-udo");
    if editor.shows("machine-edit-code") && !editor.shows("opcode-add") {
        editor.click("machine-edit-code");
    }
    editor.click("opcode-row-0");
    let pane = editor.object_editor();
    let edit = |editor: &mut Editor, value: &'static str| {
        editor.view.update(|window, cx| {
            let mount = pane
                .read(cx)
                .machine
                .as_ref()
                .unwrap()
                .opcodes
                .as_ref()
                .unwrap();
            let input = mount.panel.read(cx).editor().unwrap();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        });
        editor.view.run_until_parked();
        assert!(!editor.shows("machine-audio-modified"));
        assert!(!editor.shows("machine-apply-audio"));
    };
    edit(&mut editor, "kIn xin\nxout kIn * 2");
    assert!(editor.dirty());
    edit(&mut editor, "kIn xin\nxout kIn");
    assert!(!editor.dirty());
    editor.click("opcode-comments-tab");
    edit(&mut editor, "comment only");
    assert!(editor.dirty());
}

#[gpui::test]
fn machine_apply_mouse_press_cannot_follow_a_draft_or_run(cx: &mut TestAppContext) {
    let mut editor = Editor::open(cx, &machine_project());
    editor.start_pass();
    editor.draft("660");
    for replay in [false, true] {
        let point = editor
            .view
            .debug_bounds("machine-apply-audio")
            .unwrap()
            .center();
        editor
            .view
            .simulate_mouse_move(point, None, Modifiers::default());
        editor
            .view
            .simulate_mouse_down(point, gpui::MouseButton::Left, Modifiers::default());
        if replay {
            editor
                .view
                .update(|_, cx| editor.player.update(cx, |player, _| player.stop()));
            editor.start_pass();
        } else {
            editor.draft("880");
        }
        editor
            .view
            .simulate_mouse_up(point, gpui::MouseButton::Left, Modifiers::default());
        editor.view.run_until_parked();
        assert!(editor.dirty());
        assert_eq!(editor.status(), Some(Status::Pending));
        assert!(editor.reply("RESULT 0").is_none());
    }
    editor.click("machine-apply-audio");
    assert!(editor.reply("RESULT 0").unwrap().contains("880"));
}

#[gpui::test]
fn machine_apply_held_keys_cannot_retarget_another_placement(cx: &mut TestAppContext) {
    let xml = machine_project();
    let start = xml.find("<soundObject type=\"Machine\">").unwrap();
    let second = xml[start..]
        .split_once("</soundObject>")
        .unwrap()
        .0
        .replace("<startTime>0", "<startTime>4")
        .replace("440", "550");
    let xml = xml.replacen(
        "</soundLayer>",
        &format!("{second}</soundObject></soundLayer>"),
        1,
    );
    for key in ["enter", "space"] {
        let mut editor = Editor::open(cx, &xml);
        editor.start_pass();
        let view = editor.object_editor();
        let focus = editor
            .view
            .update(|_, cx| view.read(cx).apply_audio_focus.clone());
        editor.view.update(|window, cx| focus.focus(window, cx));
        editor.view.run_until_parked();
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        let down = |is_held| gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held,
            prefer_character_input: false,
        };
        editor.draft("660");
        for replay in [false, true] {
            editor.view.simulate_event(down(false));
            if replay {
                editor
                    .view
                    .update(|_, cx| editor.player.update(cx, |player, _| player.stop()));
                editor.start_pass();
            } else {
                editor.draft("880");
            }
            editor.view.simulate_event(down(true));
            editor.view.simulate_event(gpui::KeyUpEvent {
                keystroke: keystroke.clone(),
            });
            editor.view.run_until_parked();
            assert!(editor.dirty());
            assert_eq!(editor.status(), Some(Status::Pending));
            assert!(editor.reply("RESULT 0").is_none());
        }
        let shell = editor.shell.clone();
        editor.view.update(|window, cx| {
            assert!(shell.update(cx, |workbench, cx| {
                workbench.settle_editor_drafts(window, cx)
            }));
        });
        editor.view.run_until_parked();
        assert!(!editor.dirty());
        assert_eq!(editor.status(), Some(Status::Pending));
        assert!(editor.shows("machine-apply-audio"));
        editor.view.update(|window, cx| focus.focus(window, cx));
        editor.view.run_until_parked();
        editor.view.simulate_event(down(false));
        assert!(
            editor
                .view
                .update(|_, cx| view.read(cx).machine.as_ref().unwrap().press.is_some())
        );
        editor.click("timeline-block-0-0-1");
        let modified = editor.body().replace("550", "880");
        assert!(modified.contains("880"));
        editor.field_text(MachineTextField::InstrumentText, &modified);
        editor.view.update(|window, cx| focus.focus(window, cx));
        editor.view.run_until_parked();
        editor.view.simulate_event(down(true));
        editor.view.simulate_event(gpui::KeyUpEvent {
            keystroke: keystroke.clone(),
        });
        editor.view.run_until_parked();
        assert!(editor.dirty());
        assert_eq!(editor.status(), Some(Status::Pending));
        assert!(editor.reply("RESULT 0").is_none());
    }
}

#[gpui::test]
fn script_highlighting_follows_machine_language_and_undo(cx: &mut TestAppContext) {
    let xml = machine_project()
        .replace(
            "<outputMode>AUDIO</outputMode>",
            "<outputMode>SCORE</outputMode>",
        )
        .replace("CSOUND_SCORE", "SCRIPT");
    let mut editor = Editor::open(cx, &xml);
    editor.click("machine-tab-score");
    let panel = editor.object_editor();
    let check = |editor: &mut Editor, expected: &str| {
        editor.view.update(|_, cx| {
            let machine = panel.read(cx).machine.as_ref().unwrap();
            let language = |field| machine.field(field).input.read(cx).language_name();
            assert_eq!(language(MachineTextField::Code).as_ref(), expected);
            assert_eq!(language(MachineTextField::NoteText).as_ref(), "csound");
            assert_ne!(language(MachineTextField::CommandLine).as_ref(), expected);
            assert_eq!(
                language(MachineTextField::Comment),
                language(MachineTextField::CommandLine)
            );
        });
        assert!(!editor.view.has_pending_prompt());
    };
    check(&mut editor, "python");
    editor.click("machine-language");
    editor.click("machine-language-JavaScript");
    check(&mut editor, "javascript");
    editor.undo();
    check(&mut editor, "python");
}
