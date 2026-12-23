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
    // Without a running pass the button is disabled and keeps the draft.
    editor.draft("660");
    assert_eq!(editor.status(), Some(Status::Unavailable));
    editor.click("machine-apply-audio");
    assert!(editor.dirty(), "a disabled button commits nothing");
    editor.click("machine-cancel");

    editor.start_pass();
    assert_eq!(editor.status(), Some(Status::Current));
    editor.draft("660");
    editor.click("machine-apply-audio");
    assert!(!editor.dirty());
    assert_eq!(editor.status(), Some(Status::Applying));
    let sent = editor.reply("RESULT 0").unwrap();
    assert!(sent.contains("660"), "{sent}");
    assert_eq!(editor.status(), Some(Status::Applied));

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
