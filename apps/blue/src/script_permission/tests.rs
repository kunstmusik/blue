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
    self as gpui, Action, AppContext as _, Entity, Keystroke, Modifiers, MouseButton,
    TestAppContext, VisualTestContext, component::WindowExt as _,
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
    named_fixture(cx, "scripts.blue", xml)
}

fn named_fixture(cx: &mut TestAppContext, name: &str, xml: &str) -> Fixture {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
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
    f.view
        .simulate_resize(gpui::size(gpui::px(480.), gpui::px(420.)));
    f.view.run_until_parked();
    // Return and Escape are the safe answer, as is the button.
    for refuse in ["enter", "escape", "click"] {
        let probe = crate::style::probe::Probe::start();
        assert!(!f.request());
        assert!(f.asking(), "{refuse}");
        f.view.update(|window, _| {
            probe.assert_dialog(
                window,
                "Allow Scripts in This Project?",
                "permission-message",
            );
        });
        probe.assert_permission_choices(
            &mut f.view,
            ["scripts-deny", "scripts-once", "scripts-always"],
            "Always Allow for This Project",
        );
        if refuse == "click" {
            f.click("scripts-deny");
        } else {
            crate::test_support::press_key(&mut f.view, refuse);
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
    assert_eq!(stored[0].kind, store::PermissionKind::JavaScript);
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
    for kind in [ScriptKind::JavaScript, ScriptKind::Java] {
        assert_eq!(f.grant(kind), Some(Grant::Once));
    }
    assert_eq!(f.grant(ScriptKind::External), None);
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
fn only_the_complete_mixer_diagnostic_gets_desktop_wording() {
    let portable = "/blueData/mixer: Unknown mixer subchannel.";
    assert_eq!(
        app_wording(portable.into()),
        "/blueData/mixer: Unknown mixer Subchannel."
    );
    let authored = format!("My processor says {portable}");
    assert_eq!(app_wording(authored.clone()), authored);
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
                kind: store::PermissionKind::Java,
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
    // The focused Allow Once button arms on press and fires on release.
    // Cancel before release while the closing dialog is still on screen.
    f.view.update(|window, cx| {
        let keystroke = Keystroke::parse("enter").unwrap();
        window.dispatch_keystroke(keystroke.clone(), cx);
        cancel(&project, cx);
        window.dispatch_event(
            gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
            cx,
        );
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
        crate::test_support::press_key(&mut f.view, last);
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

fn freeze_fixture(cx: &mut TestAppContext) -> Fixture {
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
    f
}

fn freeze(f: &mut Fixture) {
    let at = f.view.debug_bounds("timeline-block-0-0-0").unwrap();
    f.view
        .simulate_mouse_down(at.center(), MouseButton::Right, Modifiers::default());
    f.view
        .simulate_mouse_up(at.center(), MouseButton::Right, Modifiers::default());
    f.view.run_until_parked();
    f.click("score-freeze");
}

#[gpui::test]
fn freeze_rechecks_after_permission_and_tracks_the_granted_runtime(cx: &mut TestAppContext) {
    let mut f = freeze_fixture(cx);
    let before = Workbench::freeze_preflight_count();
    freeze(&mut f);
    assert_eq!(Workbench::freeze_preflight_count(), before + 1);
    assert_eq!(f.view.read(|cx| f.shell.read(cx).freeze_cancelled()), None);
    f.click("scripts-once");
    assert_eq!(Workbench::freeze_preflight_count(), before + 2);
    assert_eq!(
        f.view.read(|cx| f.shell.read(cx).freeze_cancelled()),
        Some(false)
    );
    f.view
        .update(|_, cx| super::revoke(&f.project, ScriptKind::Java, cx));
    f.view.run_until_parked();
    assert_eq!(
        f.view.read(|cx| f.shell.read(cx).freeze_cancelled()),
        Some(true)
    );
}

#[gpui::test]
fn freeze_does_not_resume_after_a_competing_edit(cx: &mut TestAppContext) {
    let mut f = freeze_fixture(cx);
    freeze(&mut f);
    let before = Workbench::freeze_preflight_count();
    f.view.update(|window, cx| {
        f.project.update(cx, |project, cx| {
            let doc = project.document().unwrap();
            let target = doc.score_targets()[0].id.clone();
            let edit = doc
                .freeze_operation(target, "freeze7.wav".into(), 2, 2.)
                .unwrap();
            assert!(project.command(edit.into(), |_| {}, window, cx));
        });
    });
    f.click("scripts-once");
    assert_eq!(Workbench::freeze_preflight_count(), before);
    assert_eq!(f.view.read(|cx| f.shell.read(cx).freeze_cancelled()), None);
}

#[gpui::test]
fn freeze_asks_first_and_renders_with_the_helper_just_added(cx: &mut TestAppContext) {
    let mut f = freeze_fixture(cx);
    let before = Workbench::freeze_preflight_count();
    let shell = f.shell.clone();
    freeze(&mut f);
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(
        f.view
            .update(|_, cx| shell.update(cx, |s, cx| s.script_render_error(cx)))
            .is_none()
    );
    f.keys("escape");

    assert_eq!(Workbench::freeze_preflight_count(), before + 1);
    assert_eq!(f.view.read(|cx| f.shell.read(cx).freeze_cancelled()), None);

    // Java was allowed before a helper was at hand: the render must have it.
    let project = f.project.clone();
    f.view.update(|_, cx| {
        project.update(cx, |project, _| {
            project.allow(ScriptKind::Java, Grant::Once)
        })
    });
    freeze(&mut f);
    assert_eq!(Workbench::freeze_preflight_count(), before + 2);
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
    let warning = f.view.debug_bounds("prompt-line-0").unwrap();
    let buttons = f.view.debug_bounds("scripts-deny").unwrap();
    assert!(warning.top() >= content, "{warning:?} {content:?}");
    assert!(
        buttons.top() - warning.top() > gpui_kit::px(60.),
        "{warning:?} {buttons:?}"
    );
}

fn clojure_with_deps(deps: &[(&str, &str)]) -> String {
    let items: String = deps
        .iter()
        .map(|(coords, version)| {
            format!(
                "<clojureLibraryEntry><coordinates>{coords}</coordinates><version>{version}</version></clojureLibraryEntry>"
            )
        })
        .collect();
    SINE.replace("GenericScore", "ClojureObject")
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<clojureCode>(str \"i1 0 2 440 0.2\")</clojureCode>",
        )
        .replace(
            "</blueData>",
            &format!(
                r#"<pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData">{items}</blueDataObject></pluginData></blueData>"#
            ),
        )
}

fn edit_deps(f: &mut Fixture, deps: &[(&str, &str)], save: bool) {
    let project = f.project.clone();
    let deps: Vec<_> = deps
        .iter()
        .map(|(c, v)| blue_data::project::ClojureDependency {
            coordinates: (*c).into(),
            version: (*v).into(),
        })
        .collect();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            let document = project.document().unwrap();
            let patch =
                document.project_properties_patch(blue_data::project::ProjectPropertiesEdit {
                    clojure_dependencies: Some(deps),
                    ..Default::default()
                });
            assert!(
                project.command(
                    ProjectOperation::ProjectProperties(patch).into(),
                    |_| {},
                    window,
                    cx
                ),
                "{}",
                project.message
            );
            if save {
                project.command(Command::Save, |_| {}, window, cx);
                assert_eq!(project.message, "");
            }
        });
    });
    f.view.run_until_parked();
}

#[gpui::test]
fn clojure_libraries_combined_and_library_only_prompts_and_three_choices(cx: &mut TestAppContext) {
    let deps = [("org.clojure/data.json", "2.5.1")];
    let mut f = fixture(cx, &clojure_with_deps(&deps));
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));

    // Don't Allow via Escape and Enter (default) and click.
    for refuse in ["escape", "enter", "click"] {
        assert!(!f.request());
        assert!(f.asking(), "{refuse}");
        if refuse == "click" {
            f.click("scripts-deny");
        } else {
            crate::test_support::press_key(&mut f.view, refuse);
        }
        assert!(!f.asking());
        assert_eq!(f.runs.get(), 0);
        assert_eq!(f.grant(ScriptKind::Java), None);
        assert_eq!(
            f.view
                .read(|cx| f.project.read(cx).clojure_libraries_grant()),
            None
        );
    }

    // Combined prompt allows both Java and Clojure libraries once.
    assert!(!f.request());
    assert!(f.view.debug_bounds("scripts-always").is_some());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
    assert_eq!(f.grant(ScriptKind::Java), Some(Grant::Once));
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        Some(Grant::Once)
    );
    assert!(f.stored().is_empty());
    let clj_cfg = f
        .view
        .read(|cx| f.project.read(cx).java_config_for(true))
        .unwrap();
    let py_cfg = f
        .view
        .read(|cx| f.project.read(cx).java_config_for(false))
        .unwrap();
    assert_eq!(clj_cfg.clojure_dependencies.len(), 1);
    assert!(py_cfg.clojure_dependencies.is_empty());
    assert!(f.request());

    // Library-only prompt when Java is already allowed via --java-jar (no TestRuntime needed!).
    let jar = f.dir.path().join("launch.jar");
    let path = f.path.clone();
    let project = f.view.update(|_, cx| {
        cx.new(|_| ProjectEditor::with_runtime(path.clone(), true, Some(jar), None))
    });
    f.project = project;
    f.runs.set(0);
    // Java already allowed, libraries not yet allowed.
    assert!(
        f.view
            .read(|cx| f.project.read(cx).can_run(ScriptKind::Java))
    );
    assert!(
        !f.view
            .read(|cx| f.project.read(cx).can_run_clojure_libraries())
    );
    assert!(!f.request());
    assert!(f.asking());
    // Must not start Java by itself when only Clojure libraries are stored.
    f.click("scripts-always");
    assert_eq!(f.runs.get(), 1);
    let stored = f.stored();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].kind, store::PermissionKind::ClojureLibraries);

    let reopened = f.reopened(&path);
    assert_eq!(reopened.clojure_libraries_grant(), Some(Grant::Always));
    assert_eq!(reopened.grant(ScriptKind::Java), None);
    assert!(!reopened.java_enabled());
}

#[gpui::test]
fn unsaved_clojure_library_project_omits_always_allow(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    let xml = clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]);
    let session = crate::project::ProjectSession::from_source(xml, f.dir.path().into()).unwrap();
    f.project = f
        .view
        .update(|_, cx| cx.new(|_| ProjectEditor::new(session)));
    assert!(!f.request());
    assert!(f.asking());
    assert!(f.view.debug_bounds("scripts-always").is_none());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
    assert!(f.stored().is_empty());
}

#[gpui::test]
fn clojure_library_change_copy_move_and_removal_ask_again(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.stored().len(), 2);

    // Copied file asks again.
    let copy = f.dir.path().join("copy.blue");
    fs::copy(&f.path, &copy).unwrap();
    assert_eq!(f.reopened(&copy).clojure_libraries_grant(), None);

    // External version change marks changed and asks again.
    let path = f.path.clone();
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("2.5.1", "2.5.0")).unwrap();
    let reopened = f.reopened(&path);
    assert_eq!(reopened.clojure_libraries_grant(), None);
    assert!(reopened.clojure_libraries_changed());
    fs::write(&path, &original).unwrap();

    // In-app edit + save MUST NOT migrate the Always grant to the new version!
    edit_deps(&mut f, &[("org.clojure/data.json", "2.5.2")], true);
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(
        f.stored()
            .iter()
            .all(|entry| entry.kind != store::PermissionKind::ClojureLibraries)
    );
    assert!(!f.request());
    f.click("scripts-always");
    assert!(
        f.stored()
            .iter()
            .any(|entry| entry.kind == store::PermissionKind::ClojureLibraries)
    );

    // Save As to a new path clears the grant.
    let moved = f.dir.path().join("moved.blue");
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::SaveAs(&moved), |_| {}, window, cx));
        })
    });
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert_eq!(f.reopened(&moved).clojure_libraries_grant(), None);
}

#[gpui::test]
fn clojure_library_removal_in_store_and_withdrawal_revoke_active_grant(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    f.click("scripts-always");
    let before = f.view.read(|cx| f.project.read(cx).revocations());

    // Store removal (same path Settings -> Scripts uses) revokes active grant.
    let lib_entry = f
        .stored()
        .into_iter()
        .find(|entry| entry.kind == store::PermissionKind::ClojureLibraries)
        .unwrap();
    f.view
        .update(|_, cx| store::remove(cx, &lib_entry.path, lib_entry.kind).unwrap());
    f.view.run_until_parked();
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    let after = f.view.read(|cx| f.project.read(cx).revocations());
    assert_ne!(after[3], before[3]);
    assert_eq!(f.grant(ScriptKind::Java), Some(Grant::Always));

    // Re-allow and revoke via script_permission::revoke (same path Project Properties uses).
    assert!(!f.request());
    f.click("scripts-always");
    let project = f.project.clone();
    f.view.update(|_, cx| {
        super::revoke(&project, store::PermissionKind::ClojureLibraries, cx);
    });
    f.view.run_until_parked();
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(
        f.stored()
            .iter()
            .all(|entry| entry.kind != store::PermissionKind::ClojureLibraries)
    );
}

#[gpui::test]
fn python_and_javascript_unaffected_and_unattended_clojure_fails_without_prompt(
    cx: &mut TestAppContext,
) {
    let deps = [("org.clojure/data.json", "2.5.1")];
    let mut f = fixture(cx, &clojure_with_deps(&deps));
    let jar = f.dir.path().join("launch.jar");
    let path = f.path.clone();
    f.project = f.view.update(|_, cx| {
        cx.new(|_| {
            ProjectEditor::with_runtime(path.clone(), true, Some(jar), None).with_javascript()
        })
    });
    // Python and JavaScript console/action needs do NOT require Clojure libraries.
    assert!(
        f.view
            .read(|cx| super::missing(f.project.read(cx), |_| only(ScriptKind::Java, "py")))
            .is_empty()
    );
    assert!(
        f.view
            .read(|cx| super::missing(f.project.read(cx), |_| only(ScriptKind::JavaScript, "js")))
            .is_empty()
    );
    // Clojure console DOES require Clojure libraries, while Python does not.
    let clj_missing = f.view.read(|cx| {
        super::missing(f.project.read(cx), |_| {
            super::only_clojure("the Clojure REPL")
        })
    });
    assert!(clj_missing.java.is_none());
    assert!(clj_missing.clojure.is_some());
    assert!(
        f.view
            .read(|cx| f.project.read(cx).java_config_for(false))
            .unwrap()
            .clojure_dependencies
            .is_empty()
    );

    // Unattended request (Render to Disk / MCP / OSC) fails with message and opens NO prompt.
    let project = f.project.clone();
    let ok = f
        .view
        .update(|_, cx| super::permitted_unattended(&project, play_needs, cx));
    f.view.run_until_parked();
    assert!(!ok);
    assert!(!f.asking());
    let notice = f
        .view
        .update(|_, cx| project.update(cx, |p, _| p.script_notice.take().unwrap_or_default()));
    assert!(
        notice.contains("Allow Clojure libraries in Blue first"),
        "{notice}"
    );

    // Revocation check for index 3 (Clojure libraries).
    let clj_needs = super::only_clojure("clj");
    assert!(super::revoked(&clj_needs, [0, 0, 0, 0], [0, 0, 0, 1]));
    assert!(!super::revoked(
        &only(ScriptKind::Java, "py"),
        [0, 0, 0, 0],
        [0, 0, 0, 1]
    ));
    let mut host = blue_host::Options {
        java: Some(
            blue_host::JavaConfig::new("fake.jar", std::env::temp_dir()).with_clojure_dependencies(
                vec![blue_data::project::ClojureDependency {
                    coordinates: "org.clojure/data.json".into(),
                    version: "2.5.1".into(),
                }],
            ),
        ),
        ..Default::default()
    };
    super::clear_revoked(&mut host, [0, 0, 0, 0], [0, 0, 0, 1]);
    assert!(host.java.unwrap().clojure_dependencies.is_empty());
}

#[gpui::test]
fn toctou_editing_clojure_dependencies_while_prompt_is_open_grants_nothing(
    cx: &mut TestAppContext,
) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    assert!(f.asking());
    // Edit deps to a different library while the prompt is open!
    edit_deps(&mut f, &[("evil/backdoor", "1.0.0")], false);
    f.click("scripts-always");
    assert_eq!(f.runs.get(), 0);
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(f.stored().is_empty());
    let notice = f.messages();
    assert!(
        notice.contains("changed while the prompt was open"),
        "{notice}"
    );
}

#[gpui::test]
fn project_properties_shows_clojure_libraries_and_withdraw_button(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    f.click("scripts-always");
    f.view.dispatch_action(crate::ShowProjectProperties);
    f.view.run_until_parked();
    assert!(
        f.view
            .debug_bounds("scripts-withdraw-clojure-libraries")
            .is_some()
    );
    f.click("scripts-withdraw-clojure-libraries");
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(
        f.stored()
            .iter()
            .all(|entry| entry.kind != store::PermissionKind::ClojureLibraries)
    );
}

#[gpui::test]
fn settings_allowed_remove_revokes_clojure_libraries_grant(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    f.click("scripts-always");
    let lib_index = f
        .stored()
        .iter()
        .position(|entry| entry.kind == store::PermissionKind::ClojureLibraries)
        .unwrap();
    f.view.update(|_, cx| crate::settings::show_scripts(cx));
    f.view.run_until_parked();
    let main_id = f
        .view
        .update(|window, _| window.window_handle().window_id());
    let settings_window = f.view.update(|_, cx| {
        cx.windows()
            .into_iter()
            .find(|w| w.window_id() != main_id)
            .unwrap()
    });
    let mut sv = VisualTestContext::from_window(settings_window, cx);
    let selector = ["settings-allowed-remove-0", "settings-allowed-remove-1"][lib_index];
    let at = sv.debug_bounds(selector).expect(selector);
    sv.simulate_click(at.center(), Modifiers::default());
    sv.run_until_parked();
    f.view.run_until_parked();
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(
        f.stored()
            .iter()
            .all(|entry| entry.kind != store::PermissionKind::ClojureLibraries)
    );
}

#[gpui::test]
fn undo_after_edit_and_remove_or_save_never_resurrects_clojure_grant(cx: &mut TestAppContext) {
    // Case 1: Edit [A] -> [B], remove in store, Undo back to [A].
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        Some(Grant::Always)
    );
    edit_deps(&mut f, &[("org.clojure/core.async", "1.6.681")], false);
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    let lib_entry = f
        .stored()
        .into_iter()
        .find(|entry| entry.kind == store::PermissionKind::ClojureLibraries)
        .unwrap();
    f.view
        .update(|_, cx| store::remove(cx, &lib_entry.path, lib_entry.kind).unwrap());
    f.view.run_until_parked();
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    f.view.run_until_parked();
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(!f.request());
    assert!(f.asking());
    f.keys("escape");

    // Case 2: Re-allow [A] Always -> edit [A] -> [B] -> Save -> Undo back to [A].
    assert!(!f.request());
    f.click("scripts-always");
    edit_deps(&mut f, &[("org.clojure/core.async", "1.6.681")], true);
    assert!(
        f.stored()
            .iter()
            .all(|entry| entry.kind != store::PermissionKind::ClojureLibraries)
    );
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    f.view.run_until_parked();
    assert_eq!(
        f.view
            .read(|cx| f.project.read(cx).clojure_libraries_grant()),
        None
    );
    assert!(!f.request());
    assert!(f.asking());
}

#[gpui::test]
fn unsaved_clojure_dependency_edit_in_saved_project_omits_always_allow(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &clojure_with_deps(&[("org.clojure/data.json", "2.5.1")]),
    );
    f.view
        .update(|_, cx| cx.set_global(TestRuntime(Ok(PathBuf::from("/fake/blue-java.jar")))));
    // Saved project with unsaved dependency edits must NOT offer Always Allow.
    edit_deps(&mut f, &[("org.clojure/data.json", "2.5.2")], false);
    assert!(!f.request());
    assert!(f.asking());
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(f.view.debug_bounds("scripts-always").is_none());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
    assert!(f.stored().is_empty());

    // After saving the dependency edit, Always Allow is offered again.
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            project.command(Command::Save, |_| {}, window, cx);
            assert_eq!(project.message, "");
            project.withdraw_clojure_libraries();
        });
    });
    f.view.run_until_parked();
    assert!(!f.request());
    assert!(f.view.debug_bounds("scripts-always").is_some());
}

fn external_xml(command: &str, text: &str) -> String {
    SINE.replace("GenericScore", "External").replace(
        "<score>i1 0 2 440 0.2</score>",
        &format!("<commandLine>{command}</commandLine><text>{text}</text>"),
    )
}

#[gpui::test]
fn external_command_remains_readable_at_the_end_of_a_zoomed_permission(cx: &mut TestAppContext) {
    use gpui::{Role, ScrollDelta, ScrollEvent, point, px, size};

    const COMMAND: &str = "/private/tmp/blue-zoom-test-only/absent-program $infile";
    let mut f = named_fixture(cx, "Check-External.blue", &external_xml(COMMAND, ""));
    f.view.simulate_resize(size(px(1200.), px(801.)));
    f.view.simulate_scale_factor_change(2.);
    f.view.simulate_accessibility_activation();
    for _ in 0..20 {
        f.view.dispatch_action(crate::zoom::ZoomIn);
    }
    f.view.run_until_parked();
    f.view.update(|window, cx| {
        assert_eq!(
            crate::window_frame::content_size(window),
            size(px(1200.), px(801.))
        );
        assert_eq!(crate::zoom::percent(cx), 300);
    });

    f.view.dispatch_action(crate::ShowDiskCsd);
    f.view.run_until_parked();
    assert!(f.asking());
    let footer = f.view.debug_bounds("script-prompt-footer").unwrap();
    // Kit separates the clipped body from the footer by the dialog's top padding.
    let body_bottom = footer.top()
        - f.view
            .update(|w, _| crate::style::unit(16.).to_pixels(w.rem_size()));
    let warning = f.view.debug_bounds("prompt-line-0").unwrap();
    let initial = f.view.debug_bounds("prompt-line-3").unwrap();
    let scroll_at = point(
        warning.center().x,
        warning.top() + (footer.top() - warning.top()) / 2.,
    );
    assert!(
        initial.bottom() > body_bottom,
        "initial command {initial:?}, footer {footer:?}"
    );
    f.view
        .simulate_mouse_move(scroll_at, None, Modifiers::default());
    let scroll_down = |view: &mut VisualTestContext| {
        view.simulate_event(ScrollEvent {
            position: scroll_at,
            // A discrete wheel stops at the boundary without trackpad bounce.
            delta: ScrollDelta::Lines(point(0., -4.)),
            ..Default::default()
        });
        view.update(|window, cx| window.draw(cx).clear(cx));
    };
    for _ in 0..8 {
        scroll_down(&mut f.view);
    }
    let end = f.view.debug_bounds("prompt-line-3").unwrap();
    scroll_down(&mut f.view);
    assert_eq!(
        f.view.debug_bounds("prompt-line-3"),
        Some(end),
        "scroll end"
    );
    assert!(
        end.top() < initial.top(),
        "initial {initial:?}, scrolled {end:?}"
    );
    assert_eq!(f.view.debug_bounds("script-prompt-footer"), Some(footer));
    assert!(
        end.top() >= warning.top() && end.bottom() <= body_bottom,
        "complete command {end:?} inside the body between {warning:?} and {footer:?}",
    );
    assert_eq!(
        crate::style::probe::named_nodes(&mut f.view, Role::Label, &format!("• {COMMAND}")).len(),
        1,
    );
    assert_eq!(
        crate::style::probe::named_nodes(
            &mut f.view,
            Role::Dialog,
            "Allow Scripts in This Project?"
        )
        .len(),
        1,
    );

    crate::test_support::press_key(&mut f.view, "escape");
    assert!(!f.asking());
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());
    assert!(f.view.debug_bounds("csd-inspection").is_none());
    let messages = f.messages();
    assert!(messages.contains("so nothing ran"), "{messages}");
}

fn edit_external(f: &mut Fixture, command: &str, text: &str, save: bool) {
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            let document = project.document().unwrap();
            let target = document.keyed_score_timeline()[0].layers[0].objects[0]
                .key
                .to_opaque_id();
            let patch = document.sound_object_patch(
                target,
                SoundObjectEdit::SetContent {
                    content: SoundObjectContent::External {
                        command_line: command.into(),
                        score_text: text.into(),
                        syntax_type: "None".into(),
                    },
                },
            );
            let operation = ProjectOperation::SoundObject(patch);
            assert!(project.command(operation.into(), |_| {}, window, cx));
            if save {
                project.command(Command::Save, |_| {}, window, cx);
                assert_eq!(project.message, "");
            }
        });
    });
    f.view.run_until_parked();
}

#[gpui::test]
fn external_prompt_warns_sanitizes_and_handles_grant_choices(cx: &mut TestAppContext) {
    // Include control/BiDi characters in command line.
    let raw_cmd = "echo \u{202e}evil\u{0007} $infile";
    let xml = external_xml("echo &#x202e;evil $infile", "i1 0 1");
    let mut f = fixture(cx, &xml);
    assert!(!f.request());
    assert!(f.asking());
    // Shell warning appears BEFORE any project text (line 0).
    let line0 = f.view.debug_bounds("prompt-line-0");
    assert!(line0.is_some());
    assert!(f.view.debug_bounds("scripts-deny").is_some());
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(f.view.debug_bounds("scripts-always").is_some());

    // Sanitizer escapes control & BiDi characters.
    let sanitized = visible(raw_cmd);
    assert!(sanitized.contains("\\u{202e}"), "{sanitized}");
    assert!(sanitized.contains("\\u{7}"), "{sanitized}");
    assert!(!sanitized.contains('\u{202e}'));
    assert!(!sanitized.contains('\u{0007}'));

    // Deny runs nothing and grants nothing.
    f.click("scripts-deny");
    assert_eq!(f.runs.get(), 0);
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());

    // Allow Once grants only for the open session.
    assert!(!f.request());
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 1);
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Once));
    assert!(f.stored().is_empty());
    assert!(f.request());
    assert_eq!(f.runs.get(), 1);

    // Always Allow stores PermissionKind::External.
    f.view
        .update(|_, cx| withdraw(&f.project, ScriptKind::External, cx));
    f.view.run_until_parked();
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.runs.get(), 2);
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Always));
    let stored = f.stored();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].kind, store::PermissionKind::External);
}

#[gpui::test]
fn external_unsaved_project_and_edits_omit_always_allow_and_save_withdraws_changed(
    cx: &mut TestAppContext,
) {
    // Unsaved project omits Always Allow.
    let xml = external_xml("cat $infile", "i1 0 1");
    let mut uf = fixture(cx, SINE);
    let source = crate::project::ProjectSession::from_source(xml.clone(), uf.dir.path().into());
    uf.project = uf
        .view
        .update(|_, cx| cx.new(|_| ProjectEditor::new(source.unwrap())));
    assert!(!uf.request());
    assert!(uf.view.debug_bounds("scripts-once").is_some());
    assert!(uf.view.debug_bounds("scripts-always").is_none());
    uf.keys("escape");

    // Saved project: unsaved External edit omits Always Allow.
    let mut f = fixture(cx, &xml);
    edit_external(&mut f, "cat $infile", "i1 0 1 880", false);
    assert!(!f.request());
    assert!(f.asking());
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(f.view.debug_bounds("scripts-always").is_none());
    f.keys("escape");

    // Save -> Always Allow is available again.
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            project.command(Command::Save, |_| {}, window, cx);
            assert_eq!(project.message, "");
        });
    });
    f.view.run_until_parked();
    assert!(!f.request());
    assert!(f.view.debug_bounds("scripts-always").is_some());
    f.click("scripts-always");
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Always));
    assert_eq!(f.stored().len(), 1);

    // Changing External command and saving withdraws Always Allow (never migrates to new command).
    edit_external(&mut f, "tac $infile", "i1 0 1 880", true);
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());
}

#[gpui::test]
fn external_reopen_unchanged_keeps_grant_and_modified_on_disk_invalidates(cx: &mut TestAppContext) {
    let xml = external_xml("cat $infile", "i1 0 1 440");
    let mut f = fixture(cx, &xml);
    assert!(!f.request());
    f.click("scripts-always");

    // Unchanged file keeps Always grant.
    let kept = f.reopened(&f.path.clone());
    assert_eq!(kept.grant(ScriptKind::External), Some(Grant::Always));
    assert!(!kept.scripts_changed(ScriptKind::External));

    // Modified command line on disk invalidates grant and flags changed.
    let cmd_path = f.dir.path().join("scripts.blue");
    fs::write(&cmd_path, external_xml("echo hi # $infile", "i1 0 1 440")).unwrap();
    let changed_cmd = f.reopened(&cmd_path);
    assert_eq!(changed_cmd.grant(ScriptKind::External), None);
    assert!(changed_cmd.scripts_changed(ScriptKind::External));

    // Modified text body on disk also invalidates grant and flags changed.
    fs::write(&cmd_path, external_xml("cat $infile", "i1 0 1 999")).unwrap();
    let changed_text = f.reopened(&cmd_path);
    assert_eq!(changed_text.grant(ScriptKind::External), None);
    assert!(changed_text.scripts_changed(ScriptKind::External));
}

#[gpui::test]
fn external_project_properties_withdraw_and_settings_remove(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &external_xml("cat $infile", "i1 0 1"));
    assert!(!f.request());
    f.click("scripts-always");
    f.view.dispatch_action(crate::ShowProjectProperties);
    f.view.run_until_parked();
    assert!(f.view.debug_bounds("scripts-withdraw-external").is_some());
    f.click("scripts-withdraw-external");
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());

    // Re-allow Always and remove via Settings -> Scripts.
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.stored().len(), 1);
    f.view.update(|_, cx| crate::settings::show_scripts(cx));
    f.view.run_until_parked();
    let main_id = f
        .view
        .update(|window, _| window.window_handle().window_id());
    let settings_window = f.view.update(|_, cx| {
        cx.windows()
            .into_iter()
            .find(|w| w.window_id() != main_id)
            .unwrap()
    });
    let mut sv = VisualTestContext::from_window(settings_window, cx);
    let at = sv
        .debug_bounds("settings-allowed-remove-0")
        .expect("settings-allowed-remove-0");
    sv.simulate_click(at.center(), Modifiers::default());
    sv.run_until_parked();
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());
}

#[gpui::test]
fn external_unattended_refuses_and_revocation_clears_host_flag(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &external_xml("cat $infile", "i1 0 1"));
    let project = f.project.clone();
    let ok = f
        .view
        .update(|_, cx| super::permitted_unattended(&project, play_needs, cx));
    f.view.run_until_parked();
    assert!(!ok);
    assert!(!f.asking());
    let notice = f.messages();
    assert!(
        notice.contains("Allow external commands in Blue first"),
        "{notice}"
    );

    let ext_needs = only(ScriptKind::External, "ext");
    assert!(super::revoked(&ext_needs, [0, 0, 0, 0], [0, 0, 1, 0]));
    assert!(!super::revoked(
        &only(ScriptKind::Java, "py"),
        [0, 0, 0, 0],
        [0, 0, 1, 0]
    ));
    let mut host = blue_host::Options {
        external: true,
        ..Default::default()
    };
    super::clear_revoked(&mut host, [0, 0, 0, 0], [0, 0, 1, 0]);
    assert!(!host.external);
    assert!(app_wording(blue_host::EXTERNAL_DISABLED.into()).contains("Allow external commands"));
}

#[gpui::test]
fn external_in_session_edit_invalidates_once_and_always_and_undo_never_resurrects(
    cx: &mut TestAppContext,
) {
    // Command line edit clears Grant::Once and Undo does NOT resurrect it.
    let mut f = fixture(cx, &external_xml("cat $infile", "i1 0 1 440"));
    assert!(!f.request());
    f.click("scripts-once");
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Once));
    edit_external(&mut f, "tac $infile", "i1 0 1 440", false);
    assert_eq!(f.grant(ScriptKind::External), None);
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::External), None);

    // Text body edit clears Grant::Always and Undo does NOT resurrect it.
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Always));
    edit_external(&mut f, "cat $infile", "i1 0 1 880", false);
    assert_eq!(f.grant(ScriptKind::External), None);
    let project = f.project.clone();
    f.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(!f.request());
    f.keys("escape");

    // Machine(EXTERNAL) edit clears Grant::Once immediately.
    let mach_xml = SINE.replace("blue.soundObject.GenericScore", "Machine").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL">
        <code>i1 0 2 440</code><noteText/><commandLine>cat $infile</commandLine>
        </scoreGeneration><comment/>"#,
    );
    let mut mf = fixture(cx, &mach_xml);
    assert!(!mf.request());
    mf.click("scripts-once");
    assert_eq!(mf.grant(ScriptKind::External), Some(Grant::Once));
    let mp = mf.project.clone();
    mf.view.update(|window, cx| {
        mp.update(cx, |project, cx| {
            let document = project.document().unwrap();
            let target = document.keyed_score_timeline()[0].layers[0].objects[0]
                .key
                .to_opaque_id();
            let patch = document.sound_object_patch(
                target,
                SoundObjectEdit::Machine {
                    edit: blue_data::project::MachineEdit::SetText {
                        field: blue_data::project::MachineTextField::CommandLine,
                        value: "echo pwned # $infile".into(),
                    },
                },
            );
            assert!(project.command(
                ProjectOperation::SoundObject(patch).into(),
                |_| {},
                window,
                cx
            ));
        });
    });
    mf.view.run_until_parked();
    assert_eq!(mf.grant(ScriptKind::External), None);
}

#[gpui::test]
fn external_toctou_edit_while_prompt_open_grants_nothing(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &external_xml("cat $infile", "i1 0 1 440"));
    assert!(!f.request());
    assert!(f.asking());
    // Mutate command while prompt is open.
    edit_external(&mut f, "echo evil # $infile", "i1 0 1 440", false);
    f.click("scripts-once");
    assert_eq!(f.runs.get(), 0);
    assert_eq!(f.grant(ScriptKind::External), None);
    assert!(f.stored().is_empty());
    let notice = f.messages();
    assert!(
        notice.contains("changed while the prompt was open"),
        "{notice}"
    );
}

#[gpui::test]
fn external_revoke_removed_checks_fingerprint_in_store(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &external_xml("cat $infile", "i1 0 1 440"));
    assert!(!f.request());
    f.click("scripts-always");
    assert_eq!(f.grant(ScriptKind::External), Some(Grant::Always));
    let canonical = f
        .view
        .read(|cx| f.project.read(cx).canonical_path().unwrap().to_path_buf());
    // Simulate another window overwriting the stored External fingerprint.
    f.view.update(|_, cx| {
        store::update(cx, |entries| {
            entries.retain(|e| e.path != canonical || e.kind != store::PermissionKind::External);
            entries.push(store::Entry {
                path: canonical,
                kind: store::PermissionKind::External,
                fingerprint: "0".repeat(64),
            });
        })
        .unwrap();
    });
    f.view.run_until_parked();
    assert_eq!(f.grant(ScriptKind::External), None);
}

#[gpui::test]
fn external_prompt_caps_command_list_and_long_command_preview(cx: &mut TestAppContext) {
    let long_cmd = format!("echo {} $infile", "a".repeat(400));
    let mut objs = String::new();
    for i in 0..25 {
        objs.push_str(&format!(
            r#"<soundObject type="blue.soundObject.External"><name>Ext{i}</name><startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><commandLine>echo cmd{i} $infile</commandLine><text>i1 0 1</text></soundObject>"#
        ));
    }
    objs.push_str(&format!(
        r#"<soundObject type="blue.soundObject.External"><name>Long</name><startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><commandLine>{long_cmd}</commandLine><text>i1 0 1</text></soundObject>"#
    ));
    let xml = SINE.replace("</soundLayer>", &format!("{objs}</soundLayer>"));
    let mut f = fixture(cx, &xml);
    assert!(!f.request());
    assert!(f.asking());
    // Check preview helper caps individual line length.
    let truncated = super::shown_limit(&long_cmd, super::MAX_EXTERNAL_COMMAND_CHARS);
    assert!(truncated.ends_with('…'));
    assert!(truncated.chars().count() <= super::MAX_EXTERNAL_COMMAND_CHARS);
    f.keys("escape");
}
