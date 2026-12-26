use gpui_kit::*;
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

pub(crate) fn manual(cx: &mut App) {
    open(cx, manual_index);
}

fn open(cx: &mut App, locate: impl FnOnce() -> Result<PathBuf, String> + Send + 'static) {
    let origin = cx.active_window();
    let load = cx.background_executor().spawn(async { locate() });
    cx.spawn(async move |cx| {
        let result = load.await;
        cx.update(move |cx| match result {
            Ok(index) => cx.open_with_system(&index),
            Err(error) => report(origin, &error, cx),
        });
    })
    .detach();
}

pub(crate) fn manual_index() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Could not locate the Blue installation. {error}"))?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/_build/html");
    let (index, recovery) = match bundle_resources(&exe) {
        Some(resources) => (
            resources.join("manual/index.html"),
            "Reinstall Blue with the manual included.",
        ),
        None if !cfg!(debug_assertions) => {
            return Err("Reinstall Blue with the manual included.".into());
        }
        None => (
            source.join("index.html"),
            "Run quarto render docs/manual --to html from the Blue source checkout.",
        ),
    };
    available(index, recovery)
}

fn bundle_resources(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?;
    if bin.join("manual/index.html").is_file() {
        return Some(bin.to_path_buf());
    }
    let contents = bin.parent()?;
    (bin.ends_with("MacOS")
        && contents.ends_with("Contents")
        && contents
            .parent()?
            .extension()
            .is_some_and(|ext| ext == "app"))
    .then(|| contents.join("Resources"))
}

fn available(index: PathBuf, recovery: &str) -> Result<PathBuf, String> {
    // Inspect before opening to avoid treating a directory or special file as documentation.
    let read = || -> io::Result<()> {
        if !index.metadata()?.is_file() {
            return Err(io::Error::other("expected a regular HTML file"));
        }
        File::open(&index)?;
        Ok(())
    };
    read().map_err(|error| {
        format!(
            "The Blue Manual is unavailable at {}. {error}. {recovery}",
            index.display()
        )
    })?;
    Ok(index)
}

fn report(origin: Option<AnyWindowHandle>, error: &str, cx: &mut App) {
    let windows = cx.windows();
    if let Some(handle) = origin
        .filter(|handle| windows.contains(handle))
        .or_else(|| cx.active_window())
        .or_else(|| windows.last().copied())
    {
        _ = handle.update(cx, |_, window, cx| {
            drop(window.prompt(
                PromptLevel::Warning,
                "Blue Manual",
                Some(error),
                &["OK"],
                cx,
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{available, bundle_resources, open};
    use gpui_kit::{self as gpui, TestAppContext};
    use std::path::Path;

    #[test]
    fn bundle_index_is_relative_to_the_running_app() {
        let root = Path::new("Install Folder").join("Blue.app");
        assert_eq!(
            bundle_resources(&root.join("Contents/MacOS/Blue")),
            Some(root.join("Contents/Resources")),
        );
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Blue.exe");
        assert!(bundle_resources(&exe).is_none());
        std::fs::create_dir(dir.path().join("manual")).unwrap();
        std::fs::write(dir.path().join("manual/index.html"), "Blue").unwrap();
        assert_eq!(bundle_resources(&exe).as_deref(), Some(dir.path()));
    }

    #[gpui::test]
    fn manual_opens_a_local_file_or_reports_how_to_restore_it(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        cx.add_empty_window();
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("Blue # Manual");
        std::fs::create_dir(&directory).unwrap();
        let index = directory.join("index.html");
        let recovery = "Reinstall Blue with the manual included.";
        assert!(available(directory, recovery).is_err());

        let missing = index.clone();
        cx.update(|cx| open(cx, move || available(missing, recovery)));
        cx.run_until_parked();
        let (title, message) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Blue Manual");
        assert!(message.contains(&index.display().to_string()));
        assert!(message.contains(recovery));
        assert!(cx.opened_path().is_none());

        cx.simulate_prompt_answer("OK");
        std::fs::write(&index, "<title>Blue Manual</title>").unwrap();
        let installed = index.clone();
        cx.update(|cx| open(cx, move || available(installed, recovery)));
        cx.run_until_parked();
        assert_eq!(cx.opened_path(), Some(index));
        assert!(!cx.has_pending_prompt());
    }
}
