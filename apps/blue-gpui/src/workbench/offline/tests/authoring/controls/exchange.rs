//! Two opt-in halves of the Welcome exchange. Only the disposable working
//! copy receives an audio grant. No engine or script host runs here.
use super::super::{exchange::edit_step_and_gain, move_note, submit};
use super::{
    Entity, ProjectDocument, ProjectEditor, TestAppContext, VisualTestContext, Workbench, click,
    complete_profiles, complete_study, fs, gpui, read, recording, shortcut, test_support, welcome,
    workbench,
};
use std::{
    env,
    io::Write,
    path::{Path, PathBuf},
};

const WAV: &str = "media/source.wav";

fn exchange_dir() -> PathBuf {
    let path = PathBuf::from(env::var_os("BLUE_WELCOME_EXCHANGE_DIR").expect("exchange directory"));
    assert!(path.symlink_metadata().unwrap().is_dir());
    let dir = path.canonicalize().unwrap();
    assert_eq!(
        dir.parent().unwrap(),
        env::temp_dir().canonicalize().unwrap()
    );
    assert!(
        dir.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("blue-welcome-")
    );
    dir
}

fn publish(path: &Path, bytes: &[u8]) {
    fs::File::create_new(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

fn input(dir: &Path, name: &str) -> Vec<u8> {
    let path = dir.join(name);
    assert_eq!(path.canonicalize().unwrap(), path);
    let info = path.symlink_metadata().unwrap();
    assert!(info.is_file() && info.len() < 2_000_000);
    fs::read(path).unwrap()
}

fn profiles(dir: &Path, work: &Path, name: &str, generated: &[String; 2]) {
    let reference = |root: &Path| {
        blue_host::conventional_path(&root.join(WAV).canonicalize().unwrap())
            .to_str()
            .unwrap()
            .replace('\\', "/")
    };
    let local = reference(work);
    let shared = reference(dir);
    for (profile, csd) in ["realtime", "disk"].into_iter().zip(generated) {
        // Only relocate the generated recording reference. Retain the entire
        // score, orchestra and options from this editor's committed document.
        assert!(csd.contains(&local), "{profile} lacks {local}");
        let relocated = csd.replace(&local, &shared);
        publish(
            &dir.join(format!("{name}-{profile}.csd")),
            relocated.as_bytes(),
        );
    }
}

#[gpui::test]
#[ignore = "requires a new empty blue-welcome-* directory in BLUE_WELCOME_EXCHANGE_DIR"]
fn export_welcome_exchange(cx: &mut TestAppContext) {
    let dir = exchange_dir();
    assert!(dir.read_dir().unwrap().next().is_none());
    let (work, path, generated) = complete_study(cx);
    fs::create_dir(dir.join("media")).unwrap();
    publish(&dir.join(WAV), &fs::read(work.path().join(WAV)).unwrap());
    publish(&dir.join("rust.blue"), &fs::read(path).unwrap());
    profiles(&dir, work.path(), "rust", &generated);
}

fn open(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    path: &Path,
) -> (Entity<Workbench>, Entity<ProjectEditor>) {
    click(view, "welcome-open");
    cx.simulate_path_prompt_response(|_| Some(vec![path.to_owned()]));
    view.run_until_parked();
    let (shell, project) = workbench(view);
    cx.read(|cx| {
        let editor = project.read(cx);
        let history = editor.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        assert!(history.document().stored_scripts().is_empty());
        recording::check(history.document());
    });
    recording::consent(cx, view, &project, path.parent().unwrap());
    (shell, project)
}

#[gpui::test]
#[ignore = "requires the paired Electron prepare step in BLUE_WELCOME_EXCHANGE_DIR"]
fn receive_welcome_exchange(cx: &mut TestAppContext) {
    let dir = exchange_dir();
    let work = test_support::project_dir();
    let root = work.path();
    fs::create_dir(root.join("media")).unwrap();
    let wave = input(&dir, WAV);
    let reference = root.join("reference.wav");
    super::super::exchange::recording(&reference);
    assert!(fs::read(reference).unwrap() == wave);
    publish(&root.join(WAV), &wave);
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(root.join("recents.json"), cx));
    let mut view = welcome(cx);

    // A. Return Electron's edited composition to a fresh GPUI owner.
    let received = root.join("received.blue");
    publish(&received, &input(&dir, "electron-edited.blue"));
    let (_, first) = open(cx, &mut view, &received);
    let incoming = cx.read(|cx| complete_profiles(first.read(cx), true));
    profiles(&dir, root, "rust-received", &incoming);
    shortcut(&mut view, "shift-w");

    // B. Start independently from Electron's save of the unedited original.
    let path = root.join("study.blue");
    publish(&path, &input(&dir, "electron-original.blue"));
    let (shell, project) = open(cx, &mut view, &path);
    assert_ne!(first, project);
    let before = cx.read(|cx| complete_profiles(project.read(cx), false));
    profiles(&dir, root, "rust-original", &before);
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    // The receiving edits use typed Workbench commands, after the rendered
    // authoring and ordinary file transitions above.
    edit_step_and_gain(
        &mut view,
        &shell,
        |p| p.path == ["Mixer", "Master"] && p.name == "Volume" && p.enabled,
        -3.,
    );
    assert!(cx.read(dirty));
    let after = cx.read(|cx| complete_profiles(project.read(cx), true));
    let saved = read(&mut view, &project, xml);
    shortcut(&mut view, "s");
    assert!(!cx.read(dirty));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);

    submit(&mut view, &shell, |doc| {
        move_note(doc, &doc.piano_roll_targets()[0].id, 2.25)
    });
    let moved = read(&mut view, &project, xml);
    assert_ne!(moved, saved);
    assert!(cx.read(dirty));
    shortcut(&mut view, "z");
    assert!(!cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), saved);
    shortcut(&mut view, "shift-z");
    assert!(cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), moved);
    shortcut(&mut view, "z");
    assert!(!cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), saved);
    shortcut(&mut view, "shift-w");
    let (_, fresh) = open(cx, &mut view, &path);
    assert_ne!(fresh, project);
    assert_eq!(read(&mut view, &fresh, xml), saved);
    assert_eq!(cx.read(|cx| complete_profiles(fresh.read(cx), true)), after);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    assert!(fs::read(root.join(WAV)).unwrap() == wave);
    publish(&dir.join("rust-return.blue"), saved.as_bytes());
    profiles(&dir, root, "rust-return", &after);
    crate::recents::flush(cx);
}
