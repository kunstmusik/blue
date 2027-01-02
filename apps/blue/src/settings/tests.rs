use super::{CloseWindow, Defaults, Settings, SettingsWindow, current, show};
use crate::controls::{Service, status};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext, component::Root, px, size,
};

pub(super) fn open(cx: &mut TestAppContext) -> (VisualTestContext, Entity<Settings>) {
    cx.update(show);
    cx.run_until_parked();
    let handle = cx.read(|cx| cx.global::<SettingsWindow>().0.unwrap());
    let mut view = VisualTestContext::from_window(handle, cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let settings = view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        root.read(cx).view().clone().downcast::<Settings>().unwrap()
    });
    (view, settings)
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn navigation_and_reset_keep_other_drafts_until_cancel(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-author");
    view.simulate_keystrokes("a");
    view.run_until_parked();
    let author = cx.read(|cx| settings.read(cx).draft(cx).author);
    assert_ne!(author, saved.author);

    click(&mut view, "settings-midi");
    assert!(view.debug_bounds("settings-midi-rescan").is_some());
    assert_eq!(cx.read(|cx| settings.read(cx).draft(cx).author), author);

    click(&mut view, "settings-realtime");
    click(&mut view, "settings-sample-rate");
    view.simulate_keystrokes("x");
    view.run_until_parked();
    click(&mut view, "settings-reset");
    cx.read(|cx| {
        let draft = settings.read(cx).draft(cx);
        assert_eq!(draft.author, author);
        assert_eq!(draft.realtime, Defaults::default().realtime);
        assert_eq!(current(cx), saved);
    });

    click(&mut view, "settings-cancel");
    cx.read(|cx| assert_eq!(settings.read(cx).draft(cx), saved));
}

#[gpui::test]
fn invalid_apply_and_close_keep_the_draft_and_reopen_reads_saved_values(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| super::store::install_at(dir.path().join("settings.json"), cx));
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-disk");
    click(&mut view, "settings-ksmps");
    view.simulate_keystrokes("x");
    view.run_until_parked();
    let changed = cx.read(|cx| settings.read(cx).draft(cx));
    assert_ne!(changed.disk.ksmps, saved.disk.ksmps);

    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert!(settings.read(cx).error.as_ref().unwrap().contains("ksmps"));
        assert_eq!(settings.read(cx).draft(cx), changed);
        assert_eq!(current(cx), saved);
    });

    let (_, reopened) = open(cx);
    assert_eq!(settings, reopened);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(|cx| assert_eq!(settings.read(cx).draft(cx), changed));

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));

    let (_, replacement) = open(cx);
    assert_ne!(settings, replacement);
    cx.read(|cx| assert_eq!(replacement.read(cx).draft(cx), saved));
}

#[gpui::test]
fn apply_persists_for_future_clean_projects_only(cx: &mut TestAppContext) {
    use crate::project::ProjectEditor;
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let original = cx.read(ProjectEditor::new_project);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-author");
    view.simulate_keystrokes("a");
    view.run_until_parked();
    click(&mut view, "settings-mixer");
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert_eq!(settings.read(cx).error, None);
        assert_eq!(current(cx).author, "a");
        assert!(!current(cx).mixer);
    });
    cx.update(|cx| super::store::install_at(path, cx));
    let next = cx.read(ProjectEditor::new_project);
    for (project, author, mixer) in [(original, "", true), (next, "a", false)] {
        let history = project.history().unwrap();
        assert_eq!(
            history.document().project_properties().unwrap().author,
            author
        );
        assert_eq!(history.document().project().unwrap().mixer_enabled(), mixer);
        assert!(!history.dirty());
        assert_eq!(history.undo_label(), None);
    }
}

#[test]
fn service_port_validation_matches_the_bind_ranges() {
    use super::controls::preferred_port;

    assert_eq!(preferred_port("1023"), None);
    assert_eq!(preferred_port(" 1024 "), Some(1024));
    assert_eq!(preferred_port("65535"), Some(65535));
    for invalid in ["", "0", "65536", "+1024", "1024.0", "1 024", "１２３４"] {
        assert_eq!(preferred_port(invalid), None, "{invalid:?}");
    }
}

#[gpui::test]
fn control_service_subheadings_have_accessible_names(cx: &mut TestAppContext) {
    use crate::style::probe::assert_heading;

    crate::test_support::init(cx);
    let (mut view, _) = open(cx);
    view.simulate_resize(size(px(1100.), px(2000.)));
    view.simulate_accessibility_activation();

    click(&mut view, "settings-mcp");
    assert_heading(&mut view, "Credentials and Client Configuration");
    assert_heading(&mut view, "Permissions for the Active Project");

    click(&mut view, "settings-osc");
    assert_heading(&mut view, "Supported OSC Messages");
}

#[gpui::test]
fn service_fields_reject_invalid_ports_without_changing_settings(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    for (service, tab, default) in [
        (Service::Osc, "settings-osc", "8000"),
        (Service::Mcp, "settings-mcp", "8765"),
    ] {
        click(&mut view, tab);
        assert!(view.debug_bounds("settings-control-status").is_some());
        view.update(|window, cx| {
            let field = settings.read(cx).controls.field(service).clone();
            assert_eq!(field.read(cx).value().as_ref(), default);
            super::reset_input(&field, "1023", window, cx);
        });
        view.run_until_parked();
        assert!(view.debug_bounds("settings-control-invalid-port").is_some());
        click(&mut view, "settings-control-apply-port");
        cx.read(|cx| {
            assert!(status(service, cx).port.is_none());
            assert!(status(service, cx).error.is_none());
            assert_eq!(settings.read(cx).draft(cx), saved);
            assert_eq!(current(cx), saved);
        });
    }

    click(&mut view, "settings-apply");
    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert_eq!(cx.read(current), saved);
}

#[gpui::test]
fn enabling_a_service_applies_at_once_and_copies_a_client_configuration(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    view.simulate_resize(size(px(1100.), px(2000.)));
    click(&mut view, "settings-mcp");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    view.update(|window, cx| {
        let field = settings.read(cx).controls.field(Service::Mcp).clone();
        super::reset_input(&field, &port.to_string(), window, cx);
    });
    view.run_until_parked();

    click(&mut view, "settings-control-enabled");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(status(Service::Mcp, cx).port, Some(port));
        assert!(current(cx).mcp.enabled);
        assert_eq!(settings.read(cx).draft(cx), current(cx));
    });
    assert!(view.debug_bounds("settings-control-fallback").is_none());
    click(&mut view, "settings-copy-config");
    let copied = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert!(copied.contains(&format!("http://127.0.0.1:{port}/mcp")));
    assert!(copied.contains("Bearer "));
    assert!(view.debug_bounds("settings-copied").is_some());

    assert!(view.debug_bounds("settings-client-target").is_some());
    view.update(|_, cx| {
        settings.update(cx, |settings, cx| {
            settings.choose_client(blue_host::mcp::Client::Codex, cx)
        })
    });
    view.run_until_parked();
    click(&mut view, "settings-copy-config");
    let copied = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert!(copied.contains("bearer_token_env_var"));

    // A port that was typed and not applied stays unsaved on the way off.
    view.update(|window, cx| {
        let field = settings.read(cx).controls.field(Service::Mcp).clone();
        super::reset_input(&field, "2000", window, cx);
    });
    view.run_until_parked();
    click(&mut view, "settings-control-enabled");
    cx.read(|cx| {
        assert_eq!(status(Service::Mcp, cx).port, None);
        assert!(!current(cx).mcp.enabled);
        assert_eq!(current(cx).mcp.port, port);
    });
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains(&port.to_string())
    );
}

#[gpui::test]
fn playback_draft_preserves_a_follow_change_from_another_window(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-playback");
    click(&mut view, "settings-follow-on-start");
    cx.read(|cx| {
        assert!(!settings.read(cx).draft(cx).follow_on_start);
        assert!(current(cx).follow_on_start);
    });
    cx.update(|cx| super::save_follow(false, true, cx).unwrap());
    view.run_until_parked();
    cx.read(|cx| {
        let draft = settings.read(cx).draft(cx);
        assert!(!draft.follow);
        assert!(!draft.follow_on_start);
        assert_eq!(super::follow_preferences(cx), (false, true));
    });
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path, cx));
    assert_eq!(cx.read(super::follow_preferences), (false, false));
}

#[gpui::test]
fn realtime_driver_and_device_draft_only_commit_on_apply(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-realtime");
    let saved = cx.read(super::runtime_preferences);
    let mut next = saved.clone();
    next.engine = dir.path().join("alternate engine").display().to_string();
    next.output.module = Some("alsa".into());
    next.output.device = "dac:hw:1,0".into();
    next.output.identity = Some(blue_host::engine::audio_io::OutputIdentity {
        display_name: "Interface".into(),
        interface_name: Some("ALSA".into()),
        max_channels: None,
    });
    let draft = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings.runtime.reset(&next, window, cx);
                settings.changed(cx);
            });
        });
        view.run_until_parked();
    };
    draft(&mut view);
    cx.read(|cx| {
        assert_eq!(super::runtime_preferences(cx), saved);
        assert_eq!(settings.read(cx).draft(cx).runtime, next);
    });
    click(&mut view, "settings-cancel");
    cx.read(|cx| assert_eq!(settings.read(cx).draft(cx).runtime, saved));
    draft(&mut view);
    click(&mut view, "settings-apply");
    cx.read(|cx| assert_eq!(super::runtime_preferences(cx), next));
    cx.update(|cx| super::store::install_at(path, cx));
    cx.read(|cx| assert_eq!(super::runtime_preferences(cx), next));
}

#[gpui::test]
fn midi_import_default_applies_and_cancel_discards(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-midi");
    click(&mut view, "settings-midi-import-sound-object");
    assert!(cx.read(|cx| settings.read(cx).draft(cx).midi_import_sound_object));
    assert!(!cx.read(current).midi_import_sound_object);
    click(&mut view, "settings-cancel");
    assert!(!cx.read(|cx| settings.read(cx).draft(cx).midi_import_sound_object));
    click(&mut view, "settings-midi-import-sound-object");
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path, cx));
    assert!(cx.read(current).midi_import_sound_object);
}

fn choose(view: &mut VisualTestContext, selector: &'static str, index: usize) {
    click(view, selector);
    for _ in 0..=index {
        view.simulate_keystrokes("down");
    }
    view.simulate_keystrokes("enter");
    view.run_until_parked();
}

#[gpui::test]
fn disk_output_controls_reset_cancel_and_apply(cx: &mut TestAppContext) {
    use crate::engine::offline::command::{Container, DiskOutput, SampleFormat};
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    // Tall enough to reach every control without scrolling.
    view.simulate_resize(size(px(800.), px(1600.)));
    click(&mut view, "settings-disk");
    assert!(view.debug_bounds("settings-disk-note").is_some());
    let draft = |cx: &mut TestAppContext| cx.read(|cx| settings.read(cx).draft(cx).disk_output);
    let edit = |view: &mut VisualTestContext| {
        for toggle in [
            "settings-disk-format-enabled",
            "settings-disk-sample-enabled",
            "settings-disk-peak",
            "settings-disk-dither",
            "settings-disk-rewrite-header",
            "settings-disk-note-amps",
            "settings-disk-out-of-range",
            "settings-disk-warnings",
            "settings-disk-benchmark",
            "settings-disk-displays",
        ] {
            click(view, toggle);
        }
        choose(view, "settings-disk-format", 1);
        choose(view, "settings-disk-sample", 4);
        for field in ["settings-disk-advanced", "settings-disk-open-command"] {
            click(view, field);
            view.simulate_input("x");
            view.run_until_parked();
        }
    };

    edit(&mut view);
    let changed = draft(cx);
    assert_eq!(
        changed,
        DiskOutput {
            format_enabled: false,
            format: Container::Aiff,
            sample_enabled: false,
            sample: SampleFormat::Float,
            peak: false,
            dither: true,
            rewrite_header: false,
            note_amps: false,
            out_of_range: false,
            warnings: false,
            benchmark: false,
            displays_disabled: false,
            advanced: "x".into(),
            open_command: changed.open_command.clone(),
        }
    );
    assert_ne!(changed.open_command, DiskOutput::default().open_command);
    assert_eq!(cx.read(current).disk_output, DiskOutput::default());

    click(&mut view, "settings-reset");
    assert_eq!(draft(cx), DiskOutput::default());
    edit(&mut view);
    click(&mut view, "settings-cancel");
    assert_eq!(draft(cx), DiskOutput::default());

    edit(&mut view);
    let changed = draft(cx);
    click(&mut view, "settings-apply");
    cx.read(|cx| assert_eq!(settings.read(cx).error, None));
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    assert_eq!(cx.read(current).disk_output, changed);
}

#[gpui::test]
fn unsupported_disk_pair_keeps_the_draft_and_saved_profile(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| super::store::install_at(dir.path().join("settings.json"), cx));
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    view.simulate_resize(size(px(800.), px(1600.)));
    click(&mut view, "settings-disk");
    choose(&mut view, "settings-disk-format", 8);
    choose(&mut view, "settings-disk-sample", 4);
    let changed = cx.read(|cx| settings.read(cx).draft(cx));
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        let error = settings.read(cx).error.clone().unwrap();
        assert!(error.contains("FLAC") && error.contains("FLOAT"), "{error}");
        assert_eq!(settings.read(cx).draft(cx), changed);
        assert_eq!(current(cx), saved);
    });
    assert!(!dir.path().join("settings.json").exists());
}

#[gpui::test]
fn the_java_helper_is_explained_above_its_field_and_chosen_beside_it(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let (mut view, _) = open(cx);
    click(&mut view, "settings-scripts");
    let help = view.debug_bounds("settings-java-helper-help").unwrap();
    let field = view.debug_bounds("settings-java-helper").unwrap();
    let choose = view.debug_bounds("settings-java-helper-choose").unwrap();
    assert!(help.bottom() <= field.top());
    assert!(choose.left() >= field.right());
    assert!(choose.top() < field.bottom() && choose.bottom() > field.top());
}

#[gpui::test]
fn work_directory_is_validated_applied_reset_and_cancelled(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let preferred = dir.path().join("Blue projects");
    let preferred = preferred.to_str().unwrap();
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-general");
    click(&mut view, "settings-work-directory");
    let field = view.debug_bounds("settings-work-directory").unwrap();
    let manual = view.debug_bounds("settings-manual-url").unwrap();
    assert!(field.bottom() <= manual.top());
    assert_eq!(field.size, manual.size);
    view.update(|window, cx| {
        assert!(
            settings
                .read(cx)
                .work_directory
                .focus_handle(cx)
                .is_focused(window)
        );
    });
    let enter = |text: &str, view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let input = settings.read(cx).work_directory.clone();
            input.update(cx, |field, cx| field.set_value(text.to_owned(), window, cx));
            settings.update(cx, |_, cx| cx.notify());
        });
        view.run_until_parked();
    };
    enter("relative", &mut view);
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert!(
            settings
                .read(cx)
                .error
                .as_ref()
                .unwrap()
                .contains("Work Directory")
        );
        assert!(current(cx).work_directory.is_empty());
    });
    enter(preferred, &mut view);
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    cx.read(|cx| assert_eq!(current(cx).work_directory, preferred));
    click(&mut view, "settings-reset");
    cx.read(|cx| assert!(settings.read(cx).draft(cx).work_directory.is_empty()));
    click(&mut view, "settings-cancel");
    cx.read(|cx| {
        assert_eq!(settings.read(cx).draft(cx).work_directory, preferred);
        assert_eq!(current(cx).work_directory, preferred);
    });
    let (mut view, _) = open(cx);
    click(&mut view, "settings-general");
    click(&mut view, "settings-reset");
    click(&mut view, "settings-apply");
    assert!(
        !std::fs::read_to_string(path)
            .unwrap()
            .contains("work_directory")
    );
}

#[gpui::test]
fn the_manual_address_is_saved_only_when_valid(cx: &mut TestAppContext) {
    use super::{manual::DEFAULT_MANUAL_URL, manual_url};
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-general");
    assert!(view.debug_bounds("settings-manual-url").is_some());

    let enter = |text: &str, view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let field = settings.read(cx).manual_url.clone();
            field.update(cx, |field, cx| field.set_value(text.to_owned(), window, cx));
            settings.update(cx, |_, cx| cx.notify());
        });
        view.run_until_parked();
    };
    enter("http://example.com/manual", &mut view);
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        let error = settings.read(cx).error.clone().unwrap();
        assert!(error.contains("https: or file:"), "{error}");
        assert_eq!(manual_url(cx), DEFAULT_MANUAL_URL);
    });
    assert!(!path.exists());

    enter("file:///opt/manual/", &mut view);
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    cx.read(|cx| assert_eq!(manual_url(cx), "file:///opt/manual"));
    view.update(|_, cx| {
        assert_eq!(
            settings.read(cx).manual_url.read(cx).value().as_ref(),
            "file:///opt/manual"
        );
    });

    click(&mut view, "settings-reset");
    click(&mut view, "settings-apply");
    cx.read(|cx| assert_eq!(manual_url(cx), DEFAULT_MANUAL_URL));
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("manual_url")
    );
}

#[gpui::test]
fn an_invalid_saved_manual_address_is_reported_on_the_general_page(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| {
        super::store::install_at(path.clone(), cx);
        super::store::save_control(|d| d.manual_url = "https://example.com/m".into(), cx).unwrap();
    });
    // Only an edit on disk can leave an invalid address.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("https://example.com/m", "http://example.com/m"),
    )
    .unwrap();
    cx.update(|cx| super::store::install_at(path, cx));
    let (mut view, _) = open(cx);
    click(&mut view, "settings-general");
    assert!(view.debug_bounds("settings-manual-invalid").is_some());
    click(&mut view, "settings-reset");
    click(&mut view, "settings-apply");
    assert!(view.debug_bounds("settings-manual-invalid").is_none());
}

#[gpui::test]
fn read_opcode_help_from_manual_defaults_on_persists_off_and_resets(cx: &mut TestAppContext) {
    use super::read_opcode_help_from_manual;
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    assert!(cx.read(read_opcode_help_from_manual));

    let (mut view, settings) = open(cx);
    click(&mut view, "settings-general");
    click(&mut view, "settings-manual-help");
    assert!(!cx.read(|cx| settings.read(cx).draft(cx).read_opcode_help_from_manual));
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    assert!(!cx.read(read_opcode_help_from_manual));
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"read_opcode_help_from_manual\": false")
    );

    click(&mut view, "settings-reset");
    click(&mut view, "settings-apply");
    assert!(cx.read(read_opcode_help_from_manual));
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("read_opcode_help_from_manual")
    );
}

#[gpui::test]
fn project_defaults_controls_disabled_states_cancel_reset_and_apply(cx: &mut TestAppContext) {
    use super::project::{
        DefaultLayerGroup, DefaultUdoStyle, ProjectDefaults, SmpteFormatChoice, SnapValueChoice,
        TimeBaseChoice,
    };
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    view.simulate_resize(size(px(800.), px(1600.)));

    let draft = |cx: &mut TestAppContext| cx.read(|cx| settings.read(cx).draft(cx).project);
    assert_eq!(draft(cx), ProjectDefaults::default());

    // Disabled selects ignore clicks when their toggles are off.
    choose(&mut view, "settings-secondary-time-base", 1);
    choose(&mut view, "settings-snap-value", 4);
    assert_eq!(draft(cx), ProjectDefaults::default());

    let edit = |view: &mut VisualTestContext| {
        choose(view, "settings-layer-group", 1);
        choose(view, "settings-layer-height", 4);
        choose(view, "settings-udo-style", 0);
        choose(view, "settings-primary-time-base", 1);
        click(view, "settings-secondary-ruler-enabled");
        choose(view, "settings-secondary-time-base", 6);
        click(view, "settings-snap-enabled");
        choose(view, "settings-snap-value", 3);
        choose(view, "settings-smpte-format", 4);
    };

    edit(&mut view);
    let expected = ProjectDefaults {
        layer_group: DefaultLayerGroup::SoundObject,
        layer_height_default: 4,
        udo_style: DefaultUdoStyle::Classic,
        primary_time_base: TimeBaseChoice::Bbt,
        secondary_ruler_enabled: true,
        secondary_time_base: TimeBaseChoice::Smpte,
        snap_enabled: true,
        snap_value: SnapValueChoice::Eighth,
        smpte_format: SmpteFormatChoice::Fps29_97Df,
    };
    assert_eq!(draft(cx), expected);
    assert_eq!(cx.read(current).project, ProjectDefaults::default());

    // Cancel discards unsaved edits.
    click(&mut view, "settings-cancel");
    assert_eq!(draft(cx), ProjectDefaults::default());

    // Apply persists edits across reload.
    edit(&mut view);
    click(&mut view, "settings-apply");
    cx.read(|cx| assert_eq!(settings.read(cx).error, None));
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    assert_eq!(cx.read(current).project, expected);

    // Reset restores defaults and omits `project` on Apply.
    click(&mut view, "settings-reset");
    assert_eq!(draft(cx), ProjectDefaults::default());
    click(&mut view, "settings-apply");
    cx.read(|cx| assert_eq!(settings.read(cx).error, None));
    assert_eq!(cx.read(current).project, ProjectDefaults::default());
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"project\"")
    );
}

#[gpui::test]
fn blocked_settings_apply_keeps_the_draft_until_retry(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private-settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    let saved = cx.read(current);
    click(&mut view, "settings-mixer");
    let draft = cx.read(|cx| settings.read(cx).draft(cx));
    assert_ne!(draft.mixer, saved.mixer);

    std::fs::create_dir(&path).unwrap();
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        let error = settings.read(cx).error.as_deref().unwrap();
        assert!(error.contains("try saving again"));
        assert!(!error.contains("private-settings"));
        assert_eq!(settings.read(cx).draft(cx), draft);
        assert_eq!(current(cx), saved);
    });
    std::fs::remove_dir(&path).unwrap();
    click(&mut view, "settings-apply");
    cx.read(|cx| assert!(settings.read(cx).error.is_none()));
    cx.update(|cx| super::store::install_at(path, cx));
    assert_eq!(cx.read(current), draft);
}

#[gpui::test]
fn malformed_settings_stay_private_on_load_and_blocked_apply(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop-settings.json");
    let bytes = br#"{"private-sentinel": true}"#;
    std::fs::write(&path, bytes).unwrap();
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let warning = cx.read(super::store::warning).unwrap();
    assert!(warning.contains("Invalid settings file"));
    assert!(!warning.contains("private-sentinel"));
    let (mut view, settings) = open(cx);
    let saved = cx.read(current);
    click(&mut view, "settings-mixer");
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert_eq!(settings.read(cx).error.as_deref(), Some(warning.as_str()));
        assert_ne!(settings.read(cx).draft(cx).mixer, saved.mixer);
        assert_eq!(current(cx), saved);
    });
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[gpui::test]
fn user_python_library_is_saved_on_apply_and_captured_without_granting_java(
    cx: &mut TestAppContext,
) {
    use crate::project::{Grant, ProjectEditor};
    use blue_data::project::ScriptKind;

    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-scripts");
    assert!(view.debug_bounds("settings-user-python-lib").is_some());
    let enter = |text: &str, view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let field = settings.read(cx).user_python_lib.clone();
            field.update(cx, |field, cx| field.set_value(text.to_owned(), window, cx));
        });
        view.run_until_parked();
    };
    enter("relative", &mut view);
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert!(
            settings
                .read(cx)
                .error
                .as_ref()
                .unwrap()
                .contains("full path")
        );
        assert!(current(cx).user_python_lib.is_empty());
    });
    let folder = dir.path().join("Python 音");
    enter(folder.to_str().unwrap(), &mut view);
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let mut first = ProjectEditor::untitled();
    cx.read(|cx| {
        assert_eq!(current(cx).user_python_lib, folder.to_str().unwrap());
        crate::script_permission::restore(&mut first, cx);
        assert!(first.java_config().is_none());
        assert!(first.grant(ScriptKind::Java).is_none());
    });
    assert!(!folder.exists());
    let project_path = dir.path().join("granted.blue");
    std::fs::write(&project_path, crate::test_support::SINE).unwrap();
    let jar = dir.path().join("fake.jar");
    let mut launch = ProjectEditor::with_runtime(project_path, true, Some(jar.clone()), None);
    let mut recovered = ProjectEditor::new(
        crate::project::ProjectSession::recovered(crate::test_support::SINE.into()).unwrap(),
    );
    cx.read(|cx| {
        crate::script_permission::restore(&mut launch, cx);
        crate::script_permission::restore(&mut recovered, cx);
    });
    assert_eq!(launch.grant(ScriptKind::Java), Some(Grant::Launch));
    assert_eq!(
        launch.java_config().unwrap().user_python_lib.as_ref(),
        Some(&folder)
    );
    assert!(recovered.java_config().is_none());
    assert!(recovered.grant(ScriptKind::Java).is_none());
    recovered.allow(ScriptKind::Java, Grant::Once);
    recovered.use_helper(&jar);
    assert_eq!(
        recovered.java_config().unwrap().user_python_lib.as_ref(),
        Some(&folder)
    );
    assert!(!folder.exists());
    click(&mut view, "settings-reset");
    click(&mut view, "settings-cancel");
    assert_eq!(
        cx.read(|cx| settings.read(cx).draft(cx).user_python_lib),
        folder.to_str().unwrap()
    );
    click(&mut view, "settings-reset");
    click(&mut view, "settings-apply");
    let mut second = ProjectEditor::untitled();
    cx.read(|cx| crate::script_permission::restore(&mut second, cx));
    for editor in [&mut first, &mut second] {
        editor.allow(ScriptKind::Java, Grant::Once);
        editor.use_helper(&dir.path().join("fake.jar"));
    }
    assert_eq!(
        first.java_config().unwrap().user_python_lib.as_ref(),
        Some(&folder)
    );
    assert!(second.java_config().unwrap().user_python_lib.is_none());
    first.withdraw(ScriptKind::Java);
    assert!(first.java_config().is_none());
}

#[gpui::test]
fn project_audio_mode_tracks_toolbar_without_publishing_other_drafts(cx: &mut TestAppContext) {
    use super::AudioMode::*;
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-playback");
    click(&mut view, "settings-follow-on-start");
    cx.update(|cx| super::save_audio_mode(AlwaysOn, cx).unwrap());
    view.run_until_parked();
    cx.read(|cx| {
        let draft = settings.read(cx).draft(cx);
        assert_eq!(draft.project_audio_mode, AlwaysOn);
        assert!(!draft.follow_on_start);
        assert!(current(cx).follow_on_start);
    });
    click(&mut view, "settings-apply");
    cx.update(|cx| super::store::install_at(path, cx));
    assert_eq!(cx.read(super::audio_mode), AlwaysOn);
    click(&mut view, "settings-realtime");
    view.update(|window, cx| settings.update(cx, |settings, cx| settings.reset_panel(window, cx)));
    assert_eq!(
        cx.read(|cx| settings.read(cx).draft(cx).project_audio_mode),
        RenderOnPlay
    );
    assert_eq!(cx.read(super::audio_mode), AlwaysOn);
    view.update(|window, cx| settings.update(cx, |settings, cx| settings.cancel(window, cx)));
    assert_eq!(
        cx.read(|cx| settings.read(cx).draft(cx).project_audio_mode),
        AlwaysOn
    );
}

#[gpui::test]
fn text_selection_follows_author_focus_and_replacement(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let (mut view, settings) = open(cx);
    let author = cx.read(|cx| settings.read(cx).author.clone());
    click(&mut view, "settings-author");
    view.update(|window, cx| {
        author.update(cx, |field, cx| {
            field.set_value("Test 名", window, cx);
            field.set_selected_range(5..8, cx);
        })
    });
    view.run_until_parked();
    let check = |selected: bool| {
        cx.read(|cx| {
            let field = author.read(cx);
            assert_eq!(field.selected_range(), 5..8);
            assert_eq!(field.decorations().len(), usize::from(selected));
            if selected {
                assert_eq!(field.decorations()[0].range, 5..8);
                assert_eq!(field.decorations()[0].style.color, Some(gpui::white()));
            }
        })
    };
    check(true);
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    check(false);
    view.update(|window, cx| author.update(cx, |input, cx| input.focus(window, cx)));
    view.run_until_parked();
    check(true);
    view.simulate_keystrokes("x");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(author.read(cx).value().as_ref(), "Test x");
        assert!(author.read(cx).decorations().is_empty());
    });
}
