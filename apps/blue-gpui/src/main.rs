mod atomic_file;
mod color_picker;
mod csound;
mod editor;
mod engine;
mod fonts;
mod history;
#[cfg(target_os = "macos")]
mod macos;
mod menus;
mod panels;
mod project;
mod recents;
mod style;
#[cfg(test)]
mod test_support;
mod welcome;
mod workbench;
mod zoom;
#[cfg(feature = "zoom-probe")]
mod zoom_probe;

use gpui_kit::{
    self as gpui,
    component::{Theme, ThemeMode},
    *,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use workbench::Workbench;

gpui::actions!(
    blue,
    [
        Quit,
        NewProject,
        OpenProject,
        OpenExample,
        ImportCsd,
        ImportOrcSco,
        ImportMidiFile,
        OpenDemo,
        CloseWindow,
        SaveAsProject,
        ToggleCsd,
        ToggleFollow,
        PreviousMarker,
        NextMarker,
        Rewind,
        ToggleLoop,
        ShowScore,
        EditTempoMap,
        EditMeterMap,
        ShowOrchestra,
        ShowOpcodes,
        ShowTables,
        ShowGlobalOrchestra,
        ShowGlobalScore,
        ShowGenerated,
        ShowSource,
        ShowDetails,
        ShowProjectProperties,
        ShowBlueLive,
        ShowClips,
        ShowVirtualKeyboard,
        ShowMidiInput,
        ShowProperties,
        ShowScoreEditor,
        ShowOutput,
        ShowMixer,
        ShowLibraries,
        OpenBlueShare,
        ShowProjectSounds,
        ShowLibraryItem,
        ShowSyntax,
        ToggleGroupZoom,
        ToggleLeftDock,
        ToggleRightDock,
        ToggleBottomDock,
        ResetLayout,
        ApplyProject,
        DiscardProject,
        UndoProject,
        RedoProject,
        RevertProject,
        SaveProject
    ]
);

const RUN_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-r"
} else {
    "ctrl-r"
};
const QUIT_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else {
    "ctrl-q"
};
fn bind_actions(cx: &mut App) {
    let [new, open, close, save, save_as, apply, undo, redo] = if cfg!(target_os = "macos") {
        [
            "cmd-n",
            "cmd-o",
            "cmd-w",
            "cmd-s",
            "cmd-shift-s",
            "cmd-enter",
            "cmd-alt-z",
            "cmd-alt-shift-z",
        ]
    } else {
        [
            "ctrl-n",
            "ctrl-o",
            "ctrl-w",
            "ctrl-s",
            "ctrl-shift-s",
            "ctrl-enter",
            "ctrl-alt-z",
            "ctrl-alt-shift-z",
        ]
    };
    cx.bind_keys([
        KeyBinding::new(
            "ctrl-space",
            gpui::base::input::ShowCompletions,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(QUIT_KEY, Quit, None),
        KeyBinding::new(RUN_KEY, ToggleCsd, None),
        KeyBinding::new("shift-escape", ToggleGroupZoom, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-shift-f"
            } else {
                "ctrl-shift-f"
            },
            ToggleFollow,
            None,
        ),
        KeyBinding::new(new, NewProject, None),
        KeyBinding::new(open, OpenProject, None),
        KeyBinding::new(close, CloseWindow, None),
        KeyBinding::new(save, SaveProject, None),
        KeyBinding::new(save_as, SaveAsProject, None),
        KeyBinding::new(apply, ApplyProject, None),
        KeyBinding::new(undo, UndoProject, None),
        KeyBinding::new(redo, RedoProject, None),
    ]);
    menus::bind_panel_shortcuts(cx);
    cx.on_action(|_: &NewProject, cx| {
        open_workbench(Input::from(project::ProjectEditor::new_project()), cx)
    })
    .on_action(|_: &OpenDemo, cx| open_workbench(csd_demo(), cx))
    .on_action(|_: &Quit, cx| Workbench::quit(cx));
}

enum Input {
    Editor {
        name: String,
        text: String,
        directory: Option<PathBuf>,
    },
    Project(Box<project::ProjectEditor>),
}

impl From<project::ProjectEditor> for Input {
    fn from(preview: project::ProjectEditor) -> Self {
        Self::Project(Box::new(preview))
    }
}

fn csd_demo() -> Input {
    Input::Editor {
        name: "Glass.csd".into(),
        text: csound::STARTER.into(),
        directory: None,
    }
}

fn open_input(path: Option<PathBuf>) -> std::io::Result<Input> {
    if let Some(path) = &path
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
    {
        return Ok(Input::from(project::ProjectEditor::load(
            std::path::absolute(path)?,
        )));
    }
    let Some(path) = path else {
        return Ok(Input::from(project::ProjectEditor::untitled()));
    };
    let path = path.canonicalize()?;
    Ok(Input::Editor {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        text: std::fs::read_to_string(&path)?,
        directory: path.parent().map(Path::to_path_buf),
    })
}

fn parse_input(mut args: impl Iterator<Item = OsString>) -> std::io::Result<Input> {
    let usage = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Usage: [--edit-project] [--java-jar PATH] [--audio-root PATH] FILE.blue or FILE.csd. Only enable Java for a trusted project.",
        )
    };
    let mut edit = false;
    let mut java = None;
    let mut audio_root = None;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--edit-project") if !edit => edit = true,
            Some("--java-jar") if java.is_none() => {
                let jar = args.next().ok_or_else(usage)?;
                if jar.is_empty() || jar.to_string_lossy().starts_with("--") {
                    return Err(usage());
                }
                java = Some(std::path::absolute(jar)?);
            }
            Some("--audio-root") if audio_root.is_none() => {
                let root = args.next().ok_or_else(usage)?;
                if root.is_empty() || root.to_string_lossy().starts_with("--") {
                    return Err(usage());
                }
                // Bind the grant once to the directory selected at launch.
                let root = PathBuf::from(root).canonicalize()?;
                if !root.is_dir() {
                    return Err(usage());
                }
                audio_root = Some(root);
            }
            Some(flag) if flag.starts_with("--") => return Err(usage()),
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err(usage()),
        }
    }
    if !edit && java.is_none() && audio_root.is_none() {
        return open_input(path);
    }
    let path = path.ok_or_else(usage)?;
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("blue"))
    {
        return Err(usage());
    }
    Ok(Input::from(project::ProjectEditor::with_runtime(
        std::path::absolute(path)?,
        edit,
        java,
        audio_root,
    )))
}

fn startup_input(args: impl Iterator<Item = OsString>) -> std::io::Result<Option<Input>> {
    let mut args = args.peekable();
    if args.peek().is_none() {
        return Ok(None);
    }
    parse_input(args).map(Some)
}

fn configure(cx: &mut App) {
    gpui::init(cx);
    csound::register();
    Theme::change(ThemeMode::Dark, None, cx);
    fonts::install(cx);
    style::apply_theme(cx);
    bind_actions(cx);
}

// A native window outlives its Kit content when replace_root is used.
fn window_content_id(window: &Window, cx: &App) -> Option<EntityId> {
    window
        .root::<gpui::component::Root>()
        .flatten()
        .map(|root| root.read(cx).view().entity_id())
}

fn open_app_window<V: Render>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions::default()),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1200.), px(800.)),
            cx,
        ))),
        ..Default::default()
    };
    gpui::open_window(options, cx, move |window, cx| {
        let view = build(window, cx);
        #[cfg(target_os = "macos")]
        macos::guard(Some(cx.to_async()));
        view
    })
    .detach_and_log_err(cx);
}

fn open_workbench(input: Input, cx: &mut App) {
    open_app_window(cx, move |window, cx| {
        cx.new(|cx| Workbench::new(input, window, cx))
    });
}

fn main() -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    macos::install()?;
    #[cfg(feature = "zoom-probe")]
    if zoom_probe::run_if_requested()? {
        return Ok(());
    }
    let input = startup_input(std::env::args_os().skip(1))?;
    gpui::application()
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            configure(cx);
            zoom::install(cx, Some(zoom::preferences::Preferences::open()));
            recents::install(cx);
            workbench::preferences::install(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    #[cfg(target_os = "macos")]
                    macos::guard(None);
                    cx.quit();
                }
            })
            .detach();
            match input {
                Some(input) => open_workbench(input, cx),
                None => open_app_window(cx, |window, cx| {
                    cx.new(|cx| welcome::Welcome::new(window, cx))
                }),
            }
            cx.activate(true);
        });
    Ok(())
}
