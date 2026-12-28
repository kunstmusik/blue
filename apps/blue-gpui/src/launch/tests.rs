use super::*;
use std::fs;

const SINE: &str = include_str!("../../../../rust/fixtures/sine.blue");

fn run(args: &[&str]) -> io::Result<Option<Vec<WindowInput>>> {
    prepare(args.iter().map(OsString::from))
}

#[test]
fn resolve_caller_relative_and_local_uris_without_guessing_remote_paths() {
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(
        local_path(OsStr::new("A%20B.blue")).unwrap(),
        cwd.join("A%20B.blue")
    );
    let path = cwd.join("A #1 + é.blue");
    let url = Url::from_file_path(&path).unwrap();
    for uri in [
        url.to_string(),
        url.as_str().replacen("file:///", "file://localhost/", 1),
    ] {
        assert_eq!(local_path(OsStr::new(&uri)).unwrap(), path);
    }
    for bad in [
        "file:relative.blue",
        "file://remote/project.blue",
        "file:////remote/x.blue",
        "file:///x.blue?y",
        "file:///x.blue#y",
        "file:///x%ZZ.blue",
        "file:///x%2Fother.blue",
        "file:///%5C%5Cremote.blue",
        "file:///x%00.blue",
        "https://example.com/test.blue",
    ] {
        assert!(local_path(OsStr::new(bad)).is_err(), "{bad}");
    }
}

#[test]
fn batch_keeps_each_valid_input_in_order_and_reports_bad_paths() {
    assert!(run(&[]).unwrap().unwrap().is_empty());
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("read only.blue");
    let source = dir.path().join("source.csd");
    fs::write(&project, SINE).unwrap();
    fs::write(&source, "csd text").unwrap();
    let windows = run(&[
        Url::from_file_path(&project).unwrap().as_str(),
        "file://remote/b.blue",
        "no-extension",
        source.to_str().unwrap(),
        "copy.blue~",
    ])
    .unwrap()
    .unwrap();
    let [
        WindowInput::Document(Input::Project(editor)),
        WindowInput::Document(Input::Editor { text, .. }),
        WindowInput::Backup(backup),
    ] = &windows[..]
    else {
        panic!()
    };
    // A native file URI may use a short Windows TEMP alias. Opening it
    // pins the conventional spelling of the canonical parent.
    #[cfg(windows)]
    let project = blue_host::conventional_path(&project.canonicalize().unwrap());
    assert_eq!(editor.path(), Some(project.as_path()));
    assert!(editor.history().is_none() && !editor.javascript_enabled() && !editor.java_enabled());
    assert_eq!(text, "csd text");
    assert!(backup.ends_with("copy.blue~"));
    let error = run(&["file://remote/b.blue", "no-extension"])
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("b.blue") && error.contains("no-extension"));
}

#[test]
fn reject_ambiguous_grants_and_compile_options_before_loading() {
    for args in [
        vec!["--javascript", "a.blue", "b.blue"],
        vec!["--audio-root", ".", "a.blue", "b.blue"],
        vec!["--java-jar", "j.jar", "a.blue", "b.blue"],
        vec!["--javascript", "a.blue~"],
        vec!["--javascript", "-c", "a.blue", "b.blue"],
        vec!["--edit-project", "--compile", "a.blue"],
        vec!["-c", "a.blue", "--compile", "b.blue"],
        vec!["-o", "b.csd"],
        vec!["-c", "a.blue", "-o", "a.blue"],
        vec!["--compile", "-o", "a.csd"],
        vec!["-c", "a.blue~"],
        vec!["--output", "a.csd", "-o", "b.csd", "-c", "a.blue"],
    ] {
        assert!(run(&args).is_err(), "{args:?}");
    }
}

#[test]
fn both_compile_forms_generate_the_whole_disk_score_without_changing_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("a #1.blue");
    let source = SINE.replacen(
        "<score>",
        "<renderStartTime>1</renderStartTime><renderEndTime>1.5</renderEndTime><score>",
        1,
    );
    fs::write(&project, &source).unwrap();
    let url = Url::from_file_path(&project).unwrap();
    let target = dir.path().join("custom.csd");
    assert!(
        run(&[
            "--compile",
            url.as_str(),
            "--output",
            target.to_str().unwrap()
        ])
        .unwrap()
        .is_none()
    );
    let generated = fs::read_to_string(&target).unwrap();
    assert!(generated.contains("<CsoundSynthesizer>"));
    assert!(
        generated.lines().any(|line| line == "ksmps=1"),
        "{generated}"
    );
    assert!(generated.contains("i1\t0.0\t2\t440"), "{generated}");
    assert_eq!(fs::read_to_string(&project).unwrap(), source);
    assert!(run(&["-c", project.to_str().unwrap()]).unwrap().is_none());
    assert_eq!(
        fs::read_to_string(project.with_extension("csd")).unwrap(),
        generated
    );
}

#[test]
fn no_publication_after_denial_or_load_failure_and_no_replacement_even_at_publish() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("input.blue");
    let target = dir.path().join("saved.csd");
    let args = [
        "-c",
        project.to_str().unwrap(),
        "-o",
        target.to_str().unwrap(),
    ];
    for xml in [
        "<bad/>",
        include_str!("../../../../rust/fixtures/scripted.blue"),
    ] {
        fs::write(&project, xml).unwrap();
        let error = run(&args).err().unwrap().to_string();
        assert!(error.contains("input.blue"), "{error}");
        assert!(!target.exists());
    }
    fs::write(&target, "keep").unwrap();
    assert_eq!(
        run(&args).err().unwrap().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(publish(&target, "late").is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn unknown_and_mixed_package_switches_never_become_positional_files() {
    for args in [
        &["--invalid-option"][..],
        &["--blue-package-probe", "song.blue"],
    ] {
        let error = run(args).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("Usage:"));
    }
}

#[cfg(windows)]
#[test]
fn bare_drive_uris_never_reach_drive_relative_conversion() {
    for drive in ["C:", "C%3A", "C%3a"] {
        assert!(local_path(OsStr::new(&format!("file:///{drive}"))).is_err());
        assert_eq!(
            local_path(OsStr::new(&format!("file:///{drive}/song.blue"))).unwrap(),
            Path::new(r"C:\song.blue"),
        );
    }
}

#[test]
fn invalid_output_directory_is_diagnosed_before_the_project_is_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("bad.blue");
    fs::write(&project, "<invalid/>").unwrap();
    for parent in ["absent", "file"] {
        let path = dir.path().join(parent);
        if parent == "file" {
            fs::write(&path, "keep").unwrap();
        }
        let output = path.join("result.csd");
        let error = run(&[
            "-c",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains(&path.display().to_string()), "{error}");
        assert!(!error.contains("bad.blue"));
    }
}

#[cfg(unix)]
#[test]
fn project_alias_cannot_grant_access_to_a_recovery_copy() {
    let dir = tempfile::tempdir().unwrap();
    let alias = dir.path().join("alias.blue");
    let backup = dir.path().join("song.blue~");
    fs::write(&backup, SINE).unwrap();
    std::os::unix::fs::symlink(&backup, &alias).unwrap();
    let name = alias.to_str().unwrap();
    for args in [
        vec![name],
        vec!["--javascript", name],
        vec!["--java-jar", "helper.jar", "-c", name],
    ] {
        assert!(
            run(&args)
                .err()
                .unwrap()
                .to_string()
                .contains("recovery copy")
        );
    }
    assert!(!alias.with_extension("csd").exists());
}

#[cfg(unix)]
#[test]
fn symlink_swap_does_not_rebind_a_captured_audio_grant() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("track.blue");
    let selected = dir.path().join("approved");
    let outside = dir.path().join("other");
    fs::create_dir(&selected).unwrap();
    fs::create_dir(&outside).unwrap();
    crate::test_support::write_track_wave(&outside.join("source.wav"), 12, 34);
    fs::write(&project, crate::test_support::TRACK_MEDIA).unwrap();
    let (options, Request::Compile(input, output)) = parse(
        [
            "--audio-root".into(),
            selected.clone().into_os_string(),
            "-c".into(),
            project.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap() else {
        panic!()
    };
    fs::rename(&selected, dir.path().join("old")).unwrap();
    std::os::unix::fs::symlink(&outside, &selected).unwrap();
    let error = compile(options, input, &output).unwrap_err();
    assert!(error.to_string().contains("audio root"), "{error}");
    assert!(!output.exists());
}

use gpui_kit as gpui;
#[gpui::test]
fn launch_welcome_serializes_discovery_then_invalid_and_cancelled_backups(
    cx: &mut gpui::TestAppContext,
) {
    use gpui::{VisualTestContext, component::Root};
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let private = dir.path().join("invalid-recovery-folder");
    fs::write(&private, "not a folder").unwrap();
    cx.update(|cx| recovery::install_test(private, cx));
    let paths = ["bad.blue~", "one.blue~", "two.blue~"].map(|name| dir.path().join(name));
    for (i, file) in paths.iter().enumerate() {
        fs::write(file, if i == 0 { "<bad/>" } else { SINE }).unwrap();
    }
    let handle = cx.open_window(
        gpui::size(gpui::px(900.), gpui::px(600.)),
        move |window, cx| {
            let welcome = crate::launch_welcome(paths.into(), window, cx);
            Root::new(crate::document_content(welcome, cx), window, cx)
        },
    );
    let view = VisualTestContext::from_window(handle.into(), cx);
    for (text, answer) in [
        ("unreadable", "OK"),
        ("bad.blue~", "OK"),
        ("one.blue~", "Cancel"),
        ("two.blue~", "Cancel"),
    ] {
        view.run_until_parked();
        let detail = view.pending_prompt().unwrap().1;
        assert!(detail.contains(text), "{detail}");
        view.simulate_prompt_answer(answer);
    }
    view.run_until_parked();
    assert!(view.pending_prompt().is_none());
}

#[gpui::test]
fn mixed_launch_waits_for_private_recovery_and_asks_once_for_the_explicit_copy(
    cx: &mut gpui::TestAppContext,
) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let invalid = dir.path().join("unreadable");
    fs::write(&invalid, "not a directory").unwrap();
    let project = dir.path().join("mixed.blue");
    let backup = dir.path().join("mixed.blue~");
    let csd = dir.path().join("mixed.csd");
    fs::write(&project, SINE).unwrap();
    fs::File::options()
        .write(true)
        .open(&project)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    fs::write(&backup, SINE).unwrap();
    fs::write(&csd, "standalone").unwrap();
    // The project path is pinned at open. An explicitly requested sibling
    // through a directory alias still reserves its own recovery question.
    #[cfg(unix)]
    let backup = {
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(dir.path(), &alias).unwrap();
        alias.join("mixed.blue~")
    };
    let args = [project, csd, backup.clone(), backup].map(PathBuf::into_os_string);
    let inputs = prepare(args.into_iter()).unwrap().unwrap();
    cx.update(|cx| {
        recovery::install_test(invalid, cx);
        present(inputs, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(cx.pending_prompt().unwrap().1.contains("unreadable"));
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
    assert!(cx.pending_prompt().unwrap().1.contains("mixed.blue~"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(cx.pending_prompt().is_none());
}

#[cfg(unix)]
#[test]
fn initial_grant_is_bound_to_the_selected_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("original.blue");
    let alias = dir.path().join("alias.blue");
    fs::write(&first, SINE).unwrap();
    std::os::unix::fs::symlink(&first, &alias).unwrap();
    let inputs = run(&["--javascript", alias.to_str().unwrap()])
        .unwrap()
        .unwrap();
    let [WindowInput::Document(Input::Project(editor))] = &inputs[..] else {
        panic!()
    };
    assert_eq!(editor.path(), Some(first.canonicalize().unwrap().as_path()));
}
