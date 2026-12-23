use super::{
    TestRuntime, app_wording, cancel, fingerprint, helper, only, permit, play_needs, restore,
    saved, shown, store, visible, withdraw,
};
use crate::project::{Command, Grant, ProjectEditor};
use crate::test_support::{SINE, init, open};
use crate::workbench::Workbench;
use blue_data::project::{
    ProjectOperation, ScoreScriptLanguage, ScriptKind, SoundObjectContent, SoundObjectEdit,
};
use blue_host::osc;
use gpui_kit::{
    self as gpui, Action, AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, TestAppContext, VisualTestContext, component::WindowExt as _,
};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

const CLIPS: &str =
    include_str!("../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");

fn javascript() -> String {
    SINE.replace("GenericScore", "JavaScriptObject").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<javaScriptCode>score = 'i1 0 2 440 0.2'</javaScriptCode>",
    )
}

/// The first clip is a Python object; the Score has none.
fn python_clips() -> String {
    CLIPS
        .replacen(
            "blue.soundObject.GenericScore",
            "blue.soundObject.PythonObject",
            1,
        )
        .replace(
            "<score>i1 0 3.9 220 0.12</score>",
            "<pythonCode>score = 'i1 0 1 220 0.1'</pythonCode>",
        )
}

struct Fixture {
    dir: tempfile::TempDir,
    path: PathBuf,
    shell: Entity<Workbench>,
    view: VisualTestContext,
    project: Entity<ProjectEditor>,
    runs: Rc<Cell<u32>>,
}

fn fixture(cx: &mut TestAppContext, xml: &str) -> Fixture {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scripts.blue");
    fs::write(&path, xml).unwrap();
    // No test here may start a real engine.
    let mut defaults = crate::settings::Defaults::default();
    defaults.runtime.engine = dir.path().join("no-engine").display().to_string();
    let settings = dir.path().join("program-settings.json");
    let file = serde_json::json!({"version": 1, "defaults": defaults});
    fs::write(&settings, file.to_string()).unwrap();
    cx.update(|cx| crate::settings::install_at(settings, cx));
    let (shell, view) = open(cx, ProjectEditor::open(path.clone(), true).into());
    let project = view.read(|cx| shell.read(cx).script_project().unwrap());
    Fixture {
        dir,
        path,
        shell,
        view,
        project,
        runs: Rc::default(),
    }
}

impl Fixture {
    /// Ask as Play does, counting the times the action goes on.
    fn request(&mut self) -> bool {
        let (project, runs) = (self.project.clone(), self.runs.clone());
        let now = self.view.update(|window, cx| {
            permit(&project, play_needs, window, cx, move |_, _| {
                runs.set(runs.get() + 1)
            })
        });
        self.view.run_until_parked();
        now
    }

    fn click(&mut self, id: &'static str) {
        let at = self.view.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        self.view.simulate_click(at.center(), Modifiers::default());
        self.view.run_until_parked();
    }

    /// A whole key press: Space clicks on release.
    fn press(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.view.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        self.view.simulate_event(KeyUpEvent { keystroke });
        self.view.run_until_parked();
    }

    fn edit_script(&mut self, text: &str) {
        let project = self.project.clone();
        self.view.update(|window, cx| {
            project.update(cx, |project, cx| {
                let document = project.document().unwrap();
                let target = document.keyed_score_timeline()[0].layers[0].objects[0]
                    .key
                    .to_opaque_id();
                let patch = document.sound_object_patch(
                    target,
                    SoundObjectEdit::SetContent {
                        content: SoundObjectContent::Script {
                            language: ScoreScriptLanguage::JavaScript,
                            text: text.into(),
                            on_load_processable: false,
                        },
                    },
                );
                let operation = ProjectOperation::SoundObject(patch);
                assert!(project.command(operation.into(), |_| {}, window, cx));
            })
        });
        self.view.run_until_parked();
    }

    fn edit_script_and_save(&mut self, text: &str) {
        self.edit_script(text);
        let project = self.project.clone();
        self.view.update(|window, cx| {
            project.update(cx, |project, cx| {
                project.command(Command::Save, |_| {}, window, cx);
                assert_eq!(project.message, "");
            })
        });
        self.view.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.view.simulate_keystrokes(keys);
        self.view.run_until_parked();
    }

    fn asking(&mut self) -> bool {
        self.view.update(|window, cx| window.has_active_dialog(cx))
    }

    fn messages(&mut self) -> String {
        self.view.read(|cx| self.shell.read(cx).script_messages(cx))
    }

    fn grant(&mut self, kind: ScriptKind) -> Option<Grant> {
        self.view.read(|cx| self.project.read(cx).grant(kind))
    }

    fn stored(&mut self) -> Vec<store::Entry> {
        self.view.read(store::entries)
    }

    /// Open a file as a new window would, without the window.
    fn reopened(&mut self, path: &Path) -> ProjectEditor {
        self.view.read(|cx| {
            let mut editor = ProjectEditor::open(path.to_owned(), true);
            restore(&mut editor, cx);
            editor
        })
    }
}

#[gpui::test]
fn nothing_runs_until_the_user_allows_it(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    // Return and Escape are the safe answer, as is the button.
    for refuse in ["enter", "escape", "click"] {
        assert!(!f.request());
        assert!(f.asking(), "{refuse}");
        if refuse == "click" {
            f.click("scripts-deny");
        } else {
            f.keys(refuse);
        }
        assert!(!f.asking(), "{refuse}");
        assert_eq!(f.runs.get(), 0, "{refuse}");
        assert_eq!(f.grant(ScriptKind::JavaScript), None);
    }
    let messages = f.messages();
    assert!(messages.contains("object \""), "{messages}");

    // A second request while the prompt is open is dropped, not kept.
    assert!(!f.request());
    assert!(!f.request());
    f.click("scripts-once");
    assert!(!f.asking());
    assert_eq!(f.runs.get(), 1);
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Once));
    assert_eq!(f.grant(ScriptKind::Java), None);
    assert!(f.stored().is_empty());
    assert!(f.request());
}

#[gpui::test]
fn stopping_or_replacing_the_project_ends_the_waiting_action(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    // A pass that has not finished preparing stands for running playback.
    let shell = f.shell.clone();
    let token = f.view.update(|_, cx| {
        let player = shell.read(cx).script_player();
        player.update(cx, |player, _| player.prepare())
    });
    assert!(!f.request());
    f.click("scripts-once");
    assert!(!token.load(std::sync::atomic::Ordering::Acquire));

    f.view.update(|_, cx| {
        f.project.update(cx, |project, _| {
            project.withdraw(ScriptKind::JavaScript);
        })
    });
    f.runs.set(0);
    assert!(!f.request());
    assert!(!token.load(std::sync::atomic::Ordering::Acquire));
    f.view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.osc_command(osc::Command::ScoreStop, window, cx)
        })
    });
    f.view.run_until_parked();
    assert!(!f.asking());
    assert_eq!(f.runs.get(), 0);

    assert!(!f.request());
    f.view.update(|window, cx| {
        crate::replace_project(ProjectEditor::untitled(), window, cx);
    });
    f.view.run_until_parked();
    if f.asking() {
        f.click("scripts-once");
    }
    assert_eq!(f.runs.get(), 0);

    assert!(!f.request());
    let project = f.project.clone();
    f.view.update(|_, cx| cancel(&project, cx));
    f.view.run_until_parked();
    assert_eq!(f.runs.get(), 0);
}

#[gpui::test]
fn always_is_remembered_for_one_file_and_its_scripts(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.runs.get(), 1);
    let stored = f.stored();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].kind, ScriptKind::JavaScript);
    assert_eq!(stored[0].path, f.path.canonicalize().unwrap());

    let path = f.path.clone();
    let editor = f.reopened(&path);
    assert_eq!(editor.grant(ScriptKind::JavaScript), Some(Grant::Always));

    let copy = f.dir.path().join("copy.blue");
    fs::copy(&path, &copy).unwrap();
    assert_eq!(f.reopened(&copy).grant(ScriptKind::JavaScript), None);

    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("440 0.2", "441 0.2")).unwrap();
    let editor = f.reopened(&path);
    assert_eq!(editor.grant(ScriptKind::JavaScript), None);
    assert!(editor.scripts_changed(ScriptKind::JavaScript));
    fs::write(&path, &original).unwrap();

    // The user's own edit and Save keep it, also after reopening.
    f.edit_script_and_save("score = 'i1 0 2 880 0.2'");
    let project = f.project.clone();
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Always));
    assert_ne!(f.stored()[0].fingerprint, stored[0].fingerprint);
    assert_eq!(
        f.reopened(&path).grant(ScriptKind::JavaScript),
        Some(Grant::Always)
    );

    // A damaged store allows nothing.
    let file = f.dir.path().join("script-permissions.json");
    let bytes = fs::read(&file).unwrap();
    fs::write(&file, "{").unwrap();
    assert_eq!(f.reopened(&path).grant(ScriptKind::JavaScript), None);
    fs::write(&file, bytes).unwrap();

    // Another name starts without it.
    let other = f.dir.path().join("other.blue");
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::SaveAs(&other), |_| {}, window, cx));
        })
    });
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
    assert_eq!(f.reopened(&other).grant(ScriptKind::JavaScript), None);
}

#[gpui::test]
fn removing_the_project_ends_the_permission_in_an_open_window(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    let entry = f.stored().remove(0);
    f.view
        .update(|_, cx| store::remove(cx, &entry.path, entry.kind).unwrap());
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
    assert!(!f.request());
    assert!(f.asking());
}

#[gpui::test]
fn an_unsaved_project_cannot_be_always_allowed(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let source = crate::project::ProjectSession::from_source(javascript(), f.dir.path().into());
    let project = f
        .view
        .update(|_, cx| cx.new(|_| ProjectEditor::new(source.unwrap())));
    f.project = project;
    assert!(!f.request());
    assert!(f.view.debug_bounds("scripts-always").is_none());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
}

#[gpui::test]
fn one_prompt_covers_both_kinds(cx: &mut TestAppContext) {
    let xml = javascript().replace(
        "</soundLayer>",
        r#"<soundObject type="blue.soundObject.PythonObject"><name>Py</name><startTime>0</startTime><subjectiveDuration>2</subjectiveDuration><pythonCode>score = ''</pythonCode></soundObject></soundLayer>"#,
    );
    let mut f = fixture(cx, &xml);
    assert!(!f.request());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
    for kind in ScriptKind::ALL {
        assert_eq!(f.grant(kind), Some(Grant::Once));
    }
    let helper = f.view.read(|cx| {
        f.project
            .read(cx)
            .host_options()
            .and_then(|options| options.java)
    });
    assert!(helper.is_some());
}

#[gpui::test]
fn a_missing_helper_replaces_the_prompt_with_what_is_missing(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Err(helper::NO_HELPER))));
    let project = f.project.clone();
    let now = f.view.update(|window, cx| {
        let java = |_: &_| only(ScriptKind::Java, "a script");
        permit(&project, java, window, cx, |_, _| panic!("nothing can run"))
    });
    f.view.run_until_parked();
    assert!(!now);
    assert!(!f.view.has_pending_prompt(), "not a native alert");
    assert!(f.view.debug_bounds("scripts-settings").is_some());
    f.keys("escape");
    assert!(!f.asking());
    assert_eq!(f.grant(ScriptKind::Java), None);
}

#[gpui::test]
fn scripted_clips_leave_score_play_alone(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &python_clips());
    let shell = f.shell.clone();
    for osc in [false, true] {
        f.view.update(|window, cx| {
            if osc {
                shell.update(cx, |shell, cx| {
                    shell.osc_command(osc::Command::ScorePlay, window, cx)
                })
            } else {
                window.dispatch_action(Box::new(crate::ToggleCsd), cx)
            }
        });
        f.view.run_until_parked();
        assert!(!f.asking(), "{osc}");
        assert!(
            !f.messages().contains("Allow scripts in Blue first"),
            "{osc}"
        );
    }
}

/// Whether Project Audio was started, then end it for the next step.
fn took_power(f: &mut Fixture) -> bool {
    let shell = f.shell.clone();
    let started = f.view.read(|cx| shell.read(cx).script_playing(cx));
    f.view.update(|_, cx| {
        let player = shell.read(cx).script_player();
        player.update(cx, |player, _| player.stop());
    });
    f.view.run_until_parked();
    started
}

#[gpui::test]
fn refusing_scripts_still_powers_the_input(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &python_clips());
    f.click("blue-audio");
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(!f.view.read(|cx| f.shell.read(cx).script_playing(cx)));
    f.click("scripts-deny");
    assert!(f.messages().contains("so they do not run"));
    assert!(took_power(&mut f));

    // Without a helper it says so and still starts.
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Err(helper::NO_HELPER))));
    f.click("blue-audio");
    assert!(f.view.debug_bounds("scripts-settings").is_some());
    assert!(took_power(&mut f));
    assert_eq!(f.grant(ScriptKind::Java), None);
}

#[gpui::test]
fn osc_powers_without_asking_and_a_clip_launch_asks(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &python_clips());
    let shell = f.shell.clone();
    f.view
        .update(|window, cx| shell.update(cx, |shell, cx| shell.script_show_clips(window, cx)));
    f.view.run_until_parked();
    f.click("clips-launch-scene-0");
    assert!(f.view.debug_bounds("scripts-once").is_some());
    f.click("scripts-deny");
    assert!(!took_power(&mut f));

    f.view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.osc_command(osc::Command::BlueLiveOnOff, window, cx)
        })
    });
    f.view.run_until_parked();
    assert!(!f.asking());
    assert!(took_power(&mut f));
}

#[gpui::test]
fn text_from_a_project_cannot_rearrange_a_prompt(cx: &mut TestAppContext) {
    assert_eq!(visible("a\nb\u{202e}c"), "a\\u{a}b\\u{202e}c");
    let long = shown(&"x".repeat(200));
    assert_eq!(long.chars().count(), 60);
    assert!(long.ends_with('…'));
    assert_eq!(shown(&"é".repeat(60)), "é".repeat(60));

    let xml = javascript().replace("<name>", &format!("<name>\u{202e}{}", "y".repeat(90)));
    let mut f = fixture(cx, &xml);
    assert!(!f.request());
    f.click("scripts-deny");
    let messages = f.messages();
    assert!(!messages.contains('\u{202e}'), "{messages}");
    assert!(!messages.contains(&"y".repeat(61)), "{messages}");
}

#[test]
fn blue_words_the_command_line_advice() {
    let xml = javascript()
        .replace("JavaScriptObject", "PythonObject")
        .replace("javaScriptCode", "pythonCode");
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(document.load_xml(&xml, "p.blue", "p").ok);
    let message = blue_host::compile(&document, false, &Default::default()).unwrap_err();
    assert!(message.contains("--java-jar PATH"), "{message}");
    let message = app_wording(message);
    assert!(!message.contains("--java-jar"), "{message}");
    assert!(message.contains("Allow scripts"), "{message}");
}

#[gpui::test]
fn a_save_without_always_stores_no_new_fingerprint(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    let allowed = f.stored().remove(0);
    let original = fs::read_to_string(&f.path).unwrap();

    // Another program's change stays reported after a Save without permission.
    fs::write(&f.path, original.replace("440 0.2", "441 0.2")).unwrap();
    let path = f.path.clone();
    let mut editor = f.reopened(&path);
    f.view.update(|_, cx| saved(&mut editor, cx));
    assert_eq!(f.stored(), std::slice::from_ref(&allowed));

    // A launch option, an edit and Save: the old entry no longer describes the
    // file, and the user's edit is not another program's.
    fs::write(&path, &original).unwrap();
    let project = f.view.update(|window, cx| {
        let mut editor =
            ProjectEditor::with_runtime(path.clone(), true, None, None).with_javascript();
        restore(&mut editor, cx);
        cx.new(|cx| {
            editor.reset_draft(window, cx);
            editor
        })
    });
    f.project = project;
    f.edit_script_and_save("score = 'i1 0 2 880 0.2'");
    assert!(f.stored().is_empty());
    let editor = f.reopened(&path);
    assert_eq!(editor.grant(ScriptKind::JavaScript), None);
    assert!(!editor.scripts_changed(ScriptKind::JavaScript));
}

#[gpui::test]
fn a_save_with_nothing_remembered_leaves_the_store_alone(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    // Another version's file, which a needless update would complain about.
    let file = f.dir.path().join("script-permissions.json");
    fs::write(&file, r#"{"version":2}"#).unwrap();
    f.edit_script_and_save("score = 'i1 0 2 880 0.2'");
    assert_eq!(f.messages(), "");
}

#[gpui::test]
fn always_remembers_the_saved_scripts_not_the_unsaved_ones(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let on_disk = f.view.read(|cx| {
        let project = f.project.read(cx);
        fingerprint(project.document().unwrap(), ScriptKind::JavaScript)
    });
    f.edit_script("score = 'i1 0 2 880 0.2'");
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.stored()[0].fingerprint, on_disk);
}

#[gpui::test]
fn a_permission_that_cannot_be_stored_lasts_until_close(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let file = f.dir.path().join("script-permissions.json");
    let again = |f: &mut Fixture| {
        let project = f.project.clone();
        f.view.update(|_, cx| {
            project.update(cx, |p, _| p.withdraw(ScriptKind::JavaScript));
        });
        assert!(!f.request());
        f.click("scripts-always");
    };

    // Another version's file is left as it is.
    let newer = r#"{"version":2,"projects":[],"more":true}"#;
    fs::write(&file, newer).unwrap();
    again(&mut f);
    assert_eq!(f.runs.get(), 1);
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Once));
    assert_eq!(fs::read_to_string(&file).unwrap(), newer);
    assert!(f.messages().contains("until the project is closed"));

    // Another process is writing.
    fs::remove_file(&file).unwrap();
    let held = crate::recents::lock(&file).unwrap();
    again(&mut f);
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Once));
    assert!(!file.exists());
    drop(held);

    // What another window stored is read again before writing.
    let other = f.dir.path().join("other.blue");
    f.view.update(|_, cx| {
        store::update(cx, |entries| {
            entries.push(store::Entry {
                path: other.clone(),
                kind: ScriptKind::Java,
                fingerprint: "f".into(),
            })
        })
        .unwrap();
    });
    again(&mut f);
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Always));
    assert_eq!(f.stored().len(), 2);
}

#[gpui::test]
fn a_missing_file_does_not_keep_its_permission(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    fs::remove_file(&f.path).unwrap();
    let project = f.project.clone();
    f.view
        .update(|_, cx| withdraw(&project, ScriptKind::JavaScript, cx));
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
    assert!(f.stored().is_empty());

    // Removal in the settings reaches the open window too.
    assert!(!f.request());
    f.click("scripts-always");
    let entry = f.stored().remove(0);
    f.view
        .update(|_, cx| store::remove(cx, &entry.path, entry.kind).unwrap());
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
}

#[gpui::test]
fn an_answer_never_replaces_a_pass_that_started_meanwhile(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    f.view.dispatch_action(crate::ToggleCsd);
    f.view.run_until_parked();
    let shell = f.shell.clone();
    let token = f.view.update(|_, cx| {
        let player = shell.read(cx).script_player();
        player.update(cx, |player, _| player.prepare())
    });
    f.click("scripts-once");
    assert!(!token.load(std::sync::atomic::Ordering::Acquire));
}

#[gpui::test]
fn a_cancelled_prompt_ignores_a_late_answer(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.keys("tab");
    let project = f.project.clone();
    // The dialog is still on screen while it is being closed.
    f.view.update(|window, cx| {
        cancel(&project, cx);
        window.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
    });
    f.view.run_until_parked();
    assert_eq!(f.runs.get(), 0);
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
}

#[gpui::test]
fn the_keyboard_chooses_every_answer_and_stays_in_the_prompt(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let once = Some(Grant::Once);
    let always = Some(Grant::Always);
    // Don't Allow has the focus. Three buttons, so the fourth Tab is Once again.
    for (keys, last, grant) in [
        ("tab", "space", once),
        ("tab", "enter", once),
        ("tab tab", "space", always),
        ("tab tab", "enter", always),
        ("tab tab tab", "space", None),
        ("tab tab tab tab", "enter", once),
        ("shift-tab", "space", always),
        ("", "space", None),
    ] {
        assert!(!f.request(), "{keys} {last}");
        if !keys.is_empty() {
            f.keys(keys);
        }
        f.press(last);
        assert!(!f.asking(), "{keys} {last}");
        assert_eq!(f.grant(ScriptKind::JavaScript), grant, "{keys} {last}");
        let project = f.project.clone();
        f.view
            .update(|_, cx| withdraw(&project, ScriptKind::JavaScript, cx));
    }
}

#[gpui::test]
fn every_project_action_asks_before_anything_starts(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let epoch = f.view.read(|cx| f.shell.read(cx).script_epoch(cx));
    let actions: [&dyn Action; 5] = [
        &crate::ToggleCsd,
        &crate::RenderToDisk,
        &crate::RenderAndOpen,
        &crate::ShowDiskCsd,
        &crate::ShowRealtimeCsd,
    ];
    for action in actions {
        let boxed = action.boxed_clone();
        f.view
            .update(|window, cx| window.dispatch_action(boxed, cx));
        f.view.run_until_parked();
        assert!(
            f.view.debug_bounds("scripts-once").is_some(),
            "{}",
            action.name()
        );
        assert_eq!(
            f.view.read(|cx| f.shell.read(cx).script_epoch(cx)),
            epoch,
            "{}",
            action.name()
        );
        f.keys("escape");
    }
    // Allowing continues the action itself.
    f.view.dispatch_action(crate::ShowDiskCsd);
    f.view.run_until_parked();
    f.click("scripts-once");
    assert!(f.asking(), "the generated CSD");
}

#[gpui::test]
fn launch_options_allow_the_project_and_store_nothing(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let path = f.path.clone();
    let project = f.view.update(|_, cx| {
        let crate::Input::Project(editor) =
            crate::parse_input(["--javascript".into(), path.into_os_string()].into_iter()).unwrap()
        else {
            panic!()
        };
        cx.new(|_| *editor)
    });
    f.project = project;
    assert!(f.request());
    assert!(!f.asking());
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Launch));
    assert!(f.stored().is_empty());
}

#[gpui::test]
fn audition_and_machine_apply_ask_before_anything_starts(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    let shell = f.shell.clone();
    let epoch = f.view.read(|cx| shell.read(cx).script_epoch(cx));
    f.click("timeline-block-0-0-0");
    f.view
        .update(|window, cx| shell.update(cx, |shell, cx| shell.script_audition(window, cx)));
    f.view.run_until_parked();
    assert!(f.view.debug_bounds("scripts-once").is_some(), "audition");
    assert_eq!(f.view.read(|cx| shell.read(cx).script_epoch(cx)), epoch);
    f.keys("escape");

    f.view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.script_apply_audio("target".into(), window, cx)
        })
    });
    f.view.run_until_parked();
    assert!(f.view.debug_bounds("scripts-once").is_some(), "apply");
    assert_eq!(f.view.read(|cx| shell.read(cx).script_epoch(cx)), epoch);
}

#[gpui::test]
fn freeze_asks_first_and_renders_with_the_helper_just_added(cx: &mut TestAppContext) {
    // Freeze takes a plain phrase; its script here is an instrument.
    let xml = SINE.replace(
        "</arrangement>",
        r#"<instrumentAssignment arrangementId="2" isEnabled="true"><instrument type="blue.orchestra.PythonInstrument" enabled="true"><name>Py</name><instrumentText>instrument = 'out 0'</instrumentText></instrument></instrumentAssignment></arrangement>"#,
    );
    assert_ne!(xml, SINE);
    let mut f = fixture(cx, &xml);
    let audio = f.dir.path().canonicalize().unwrap();
    let path = audio.join("scripts.blue");
    f.view.update(|window, cx| {
        let editor = ProjectEditor::with_runtime(path, true, None, Some(audio));
        crate::replace_project(editor, window, cx);
    });
    f.view.run_until_parked();
    f.shell = f.view.update(|window, cx| {
        let root = window
            .root::<gpui_kit::component::Root>()
            .flatten()
            .unwrap();
        crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .unwrap()
    });
    f.project = f.view.read(|cx| f.shell.read(cx).script_project().unwrap());
    let freeze = |f: &mut Fixture| {
        let at = f.view.debug_bounds("timeline-block-0-0-0").unwrap();
        f.view
            .simulate_mouse_down(at.center(), MouseButton::Right, Modifiers::default());
        f.view
            .simulate_mouse_up(at.center(), MouseButton::Right, Modifiers::default());
        f.view.run_until_parked();
        f.click("score-freeze");
    };
    let shell = f.shell.clone();
    freeze(&mut f);
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(
        f.view
            .update(|_, cx| shell.update(cx, |s, cx| s.script_render_error(cx)))
            .is_none()
    );
    f.keys("escape");

    // Java was allowed before a helper was at hand: the render must have it.
    let project = f.project.clone();
    f.view.update(|_, cx| {
        project.update(cx, |project, _| {
            project.allow(ScriptKind::Java, Grant::Once)
        })
    });
    freeze(&mut f);
    assert!(f.view.debug_bounds("scripts-once").is_none());
    let error = f
        .view
        .update(|_, cx| shell.update(cx, |s, cx| s.script_render_error(cx)))
        .expect("a render with a helper that is not there");
    assert!(error.contains("Cannot open Java helper"), "{error}");
}

#[gpui::test]
fn revert_does_not_bring_back_a_withdrawn_launch_permission(cx: &mut TestAppContext) {
    let f = fixture(cx, SINE);
    let jar = f.dir.path().join("java.jar");
    let mut editor = ProjectEditor::with_runtime(f.path.clone(), true, Some(jar.clone()), None);
    let reverted = editor.reload_from_disk().unwrap();
    assert_eq!(reverted.grant(ScriptKind::Java), Some(Grant::Launch));
    editor.withdraw(ScriptKind::Java);
    let reverted = editor.reload_from_disk().unwrap();
    assert_eq!(reverted.grant(ScriptKind::Java), None);
    assert_eq!(reverted.launch_jar(), Some(jar.as_path()));
}

/// Launch a clip while Project Audio runs without clips, and give the reason shown.
fn launch_on_input_only(f: &mut Fixture) -> String {
    let shell = f.shell.clone();
    f.view
        .update(|window, cx| shell.update(cx, |shell, cx| shell.script_show_clips(window, cx)));
    f.view.run_until_parked();
    let epoch = f.view.read(|cx| shell.read(cx).script_epoch(cx));
    f.click("clips-launch-scene-0");
    assert!(f.view.debug_bounds("scripts-once").is_none(), "no question");
    assert_eq!(f.view.read(|cx| shell.read(cx).script_epoch(cx)), epoch);
    assert!(f.view.read(|cx| shell.read(cx).script_playing(cx)));
    let (_, reason) = f.view.pending_prompt().expect("a reason");
    f.view.simulate_prompt_answer("OK");
    reason
}

#[gpui::test]
fn a_clip_launch_on_input_only_says_why_and_leaves_the_input(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &python_clips());
    f.click("blue-audio");
    f.click("scripts-deny");
    let reason = launch_on_input_only(&mut f);
    assert!(reason.contains("scripts were not allowed"), "{reason}");
    assert!(took_power(&mut f));

    let shell = f.shell.clone();
    f.view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.osc_command(osc::Command::BlueLiveOnOff, window, cx)
        })
    });
    f.view.run_until_parked();
    let reason = launch_on_input_only(&mut f);
    assert!(reason.contains("scripts were not allowed"), "{reason}");
    assert!(took_power(&mut f));

    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Err(helper::NO_HELPER))));
    f.click("blue-audio");
    f.keys("escape");
    let reason = launch_on_input_only(&mut f);
    assert!(reason.contains(helper::NO_HELPER), "{reason}");
}

#[gpui::test]
fn a_failed_store_write_keeps_what_was_already_remembered(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    let file = f.dir.path().join("script-permissions.json");
    let held = crate::recents::lock(&file).unwrap();
    let project = f.project.clone();
    f.view.update(|window, cx| {
        let java = |_: &_| only(ScriptKind::Java, "a script");
        permit(&project, java, window, cx, |_, _| {});
    });
    f.view.run_until_parked();
    f.click("scripts-always");
    assert_eq!(f.grant(ScriptKind::Java), Some(Grant::Once));
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Always));
    drop(held);
}

#[gpui::test]
fn removing_an_entry_that_is_already_gone_still_updates_windows(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &javascript());
    assert!(!f.request());
    f.click("scripts-always");
    let entry = f.stored().remove(0);
    // Another process removed it: this one has not been told.
    fs::remove_file(f.dir.path().join("script-permissions.json")).unwrap();
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::JavaScript), Some(Grant::Always));
    f.view
        .update(|_, cx| store::remove(cx, &entry.path, entry.kind).unwrap());
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::JavaScript), None);
}

#[gpui::test]
fn a_low_window_at_high_zoom_keeps_the_warning_below_the_title_bar(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &python_clips());
    crate::window_frame::tests::decorate(&mut f.view, Default::default());
    while f.view.update(|_, cx| crate::zoom::percent(cx)) < 300 {
        f.view.dispatch_action(crate::zoom::ZoomIn);
        f.view.run_until_parked();
    }
    f.view
        .simulate_resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(600.)));
    f.view.run_until_parked();
    let project = f.project.clone();
    f.view.update(|window, cx| {
        let java = |_: &_| only(ScriptKind::Java, "a script");
        permit(&project, java, window, cx, |_, _| {});
    });
    f.view.run_until_parked();
    let content = f.view.debug_bounds("window-content").unwrap().top();
    let warning = f.view.debug_bounds("scripts-line-0").unwrap();
    let buttons = f.view.debug_bounds("scripts-deny").unwrap();
    assert!(warning.top() >= content, "{warning:?} {content:?}");
    assert!(
        buttons.top() - warning.top() > gpui_kit::px(60.),
        "{warning:?} {buttons:?}"
    );
}
