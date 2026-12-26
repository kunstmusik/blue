mod about;
mod atomic_file;
mod audio_file_version;
mod color_picker;
mod controls;
mod csound;
mod editor;
mod engine;
mod file_dialog;
mod fonts;
mod history;
#[cfg(target_os = "macos")]
mod macos;
mod menus;
mod panels;
mod preference_warnings;
mod project;
mod recents;
mod recovery;
mod script_permission;
mod settings;
mod style;
#[cfg(test)]
mod test_support;
mod welcome;
mod window_frame;
mod window_layout;
mod workbench;
mod zoom;
#[cfg(feature = "zoom-probe")]
mod zoom_probe;

use gpui_kit::{
    self as gpui,
    component::{Theme, ThemeMode, WindowExt},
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
        ShowSettings,
        ShowAbout,
        ShowManual,
        NewProject,
        OpenProject,
        NoRecentProjects,
        ClearRecentProjects,
        OpenExample,
        ImportCsd,
        ImportOrcSco,
        ImportMidiFile,
        OpenDemo,
        CloseProject,
        CloseWindow,
        SaveAsProject,
        ToggleCsd,
        RenderStopProject,
        AuditionScoreObjects,
        ToggleFollow,
        ToggleFollowOnStart,
        PreviousMarker,
        NextMarker,
        AddMarker,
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
        ShowProjectProperties,
        ShowBlueLive,
        EvaluateCsound,
        ShowClips,
        ShowVirtualKeyboard,
        ShowScratchPad,
        ShowJavaScriptConsole,
        ShowPythonConsole,
        ShowClojureConsole,
        ReinitializeJavaScript,
        ReinitializeJython,
        OpenCodeRepository,
        OpenFTableConverter,
        OpenCsoundOptions,
        OpenMissingAudioAssets,
        ShowAudioPlayer,
        ShowSoundFontViewer,
        ShowFileManager,
        ShowMarkers,
        ShowUndoHistory,
        ShowMidiInput,
        ShowProperties,
        ShowScoreEditor,
        ShowOutput,
        ClearOutput,
        ShowMixer,
        ShowLibraries,
        OpenBlueShare,
        ShowProjectSounds,
        ShowLibraryItem,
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

gpui::actions!(
    blue,
    [
        RenderToDisk,
        RenderAndPlay,
        RenderAndOpen,
        ExportGeneratedCsd,
        ShowDiskCsd,
        ShowRealtimeCsd,
        OpenEffectsLibrary
    ]
);

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = blue, no_json)]
pub(crate) struct OpenRecentProject {
    pub(crate) path: PathBuf,
}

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
fn recents_action_blocked(cx: &mut App) -> bool {
    let Some(active) = cx.active_window() else {
        return false;
    };
    active
        .update(cx, |root, window, cx| {
            if window.has_active_dialog(cx) {
                return true;
            }
            let Ok(root) = root.downcast::<gpui::component::Root>() else {
                return false;
            };
            let view = window_content(root.read(cx), cx);
            if let Ok(welcome) = view.clone().downcast::<welcome::Welcome>() {
                return welcome.read(cx).picking;
            }
            if let Ok(shell) = view.downcast::<Workbench>() {
                let (picking, frames) = {
                    let shell = shell.read(cx);
                    (shell.picking, shell.control_frames())
                };
                return picking || Workbench::frame_has_modal(frames, cx);
            }
            false
        })
        .unwrap_or(false)
}

fn alert_active_or_log(message: &str, cx: &mut App) {
    let shown = cx
        .active_window()
        .and_then(|active| {
            active
                .update(cx, |_, window, cx| {
                    if window.has_active_dialog(cx) {
                        return false;
                    }
                    workbench::files::alert(message, window, cx);
                    true
                })
                .ok()
        })
        .unwrap_or(false);
    if !shown {
        eprintln!("{message}");
    }
}

fn bind_actions(cx: &mut App) {
    let [new, open, close, save, save_as, apply, undo, redo] = if cfg!(target_os = "macos") {
        [
            "cmd-n",
            "cmd-o",
            "cmd-w",
            "cmd-s",
            "cmd-shift-s",
            "cmd-enter",
            "cmd-z",
            "cmd-shift-z",
        ]
    } else {
        [
            "ctrl-n",
            "ctrl-o",
            "ctrl-w",
            "ctrl-s",
            "ctrl-shift-s",
            "ctrl-enter",
            "ctrl-z",
            "ctrl-shift-z",
        ]
    };
    let loop_key = if cfg!(target_os = "macos") {
        "cmd-l"
    } else {
        "ctrl-l"
    };
    cx.bind_keys([
        KeyBinding::new(
            "ctrl-space",
            gpui::base::input::ShowCompletions,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "f1",
            gpui::base::input::ShowHover,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(QUIT_KEY, Quit, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-,"
            } else {
                "ctrl-,"
            },
            ShowSettings,
            None,
        ),
        KeyBinding::new(RUN_KEY, ToggleCsd, None),
        KeyBinding::new("f9", RenderStopProject, None),
        KeyBinding::new(loop_key, ToggleLoop, None),
        KeyBinding::new(loop_key, ClearOutput, Some("OutputLog")),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-shift-a"
            } else {
                "ctrl-shift-a"
            },
            AuditionScoreObjects,
            None,
        ),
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
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-shift-w"
            } else {
                "ctrl-shift-w"
            },
            CloseProject,
            None,
        ),
        KeyBinding::new(save, SaveProject, None),
        KeyBinding::new(save_as, SaveAsProject, None),
        KeyBinding::new(apply, ApplyProject, None),
        KeyBinding::new(
            "ctrl-enter",
            EvaluateCsound,
            Some("CsoundEvaluation > Input"),
        ),
        #[cfg(target_os = "macos")]
        KeyBinding::new(
            "cmd-enter",
            EvaluateCsound,
            Some("CsoundEvaluation > Input"),
        ),
        // Keep the conventional Windows alias on the same action.
        #[cfg(target_os = "windows")]
        KeyBinding::new("ctrl-y", gpui::component::input::Redo, None),
        KeyBinding::new(undo, gpui::component::input::Undo, None),
        KeyBinding::new(redo, gpui::component::input::Redo, None),
    ]);
    let (render, export) = if cfg!(target_os = "macos") {
        ("cmd-shift-f9", "cmd-g")
    } else {
        ("ctrl-shift-f9", "ctrl-g")
    };
    cx.bind_keys([
        KeyBinding::new(render, RenderToDisk, None),
        KeyBinding::new("shift-f9", RenderAndPlay, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-shift-g"
            } else {
                "ctrl-shift-g"
            },
            ShowDiskCsd,
            None,
        ),
        KeyBinding::new(export, ExportGeneratedCsd, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-m"
            } else {
                "ctrl-m"
            },
            AddMarker,
            None,
        ),
    ]);
    menus::bind_panel_shortcuts(cx);
    cx.on_action(|_: &NewProject, cx| {
        open_workbench(Input::from(project::ProjectEditor::new_project(cx)), cx)
    })
    .on_action(|action: &OpenRecentProject, cx| {
        let path = action.path.clone();
        // Defer so any active window borrow from dispatch_action has released
        // before checking modal/picker guards or presenting an error alert.
        cx.defer(move |cx| {
            if recents_action_blocked(cx) {
                return;
            }
            match workbench::files::project_path(path, false) {
                Ok(path) => {
                    let preview = project::ProjectEditor::open(path.clone(), true);
                    if preview.history().is_some() {
                        open_workbench(Input::from(preview), cx);
                    } else {
                        let message = format!(
                            "Could not open {}.\n\n{}",
                            path.display(),
                            preview.diagnostics().join("\n")
                        );
                        if let Some(active) = cx.active_window() {
                            let _ = active.update(cx, |_, window, cx| {
                                recovery::failed_open(path, message, window, cx)
                            });
                        } else {
                            alert_active_or_log(&message, cx);
                        }
                    }
                }
                Err(message) => alert_active_or_log(&message, cx),
            }
        });
    })
    .on_action(|_: &ClearRecentProjects, cx| {
        cx.defer(|cx| {
            if recents_action_blocked(cx) {
                return;
            }
            recents::clear(cx, |cx| {
                alert_active_or_log("Could not clear recent projects. Try again.", cx);
            });
        });
    })
    .on_action(|_: &OpenDemo, cx| open_workbench(csd_demo(), cx))
    .on_action(|_: &ShowSettings, cx| cx.defer(settings::show))
    .on_action(|_: &ShowAbout, cx| cx.defer(about::show))
    .on_action(|_: &ShowManual, cx| cx.defer(about::manual))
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
            "Usage: [--edit-project] [--java-jar PATH] [--javascript] [--audio-root PATH] FILE.blue or FILE.csd. Only enable scripts for a trusted .blue project.",
        )
    };
    let mut edit = false;
    let mut java = None;
    let mut javascript = false;
    let mut audio_root = None;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--edit-project") if !edit => edit = true,
            Some("--javascript") if !javascript => javascript = true,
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
    if !edit && !javascript && java.is_none() && audio_root.is_none() {
        return open_input(path);
    }
    let path = path.ok_or_else(usage)?;
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("blue"))
    {
        return Err(usage());
    }
    let editor =
        project::ProjectEditor::with_runtime(std::path::absolute(path)?, edit, java, audio_root);
    Ok(Input::from(if javascript {
        editor.with_javascript()
    } else {
        editor
    }))
}

fn startup_input(args: impl Iterator<Item = OsString>) -> std::io::Result<Option<Input>> {
    let mut args = args.peekable();
    if args.peek().is_none() {
        return Ok(None);
    }
    parse_input(args).map(Some)
}

fn configure(cx: &mut App) {
    workbench::offline::install(cx);
    gpui::init(cx);
    csound::register();
    Theme::change(ThemeMode::Dark, None, cx);
    fonts::install(cx);
    style::apply_theme(cx);
    bind_actions(cx);
}

// Kit registers component state per native window. Keep its Root alive across
// New, Open and Revert so releasing the old document cannot unregister it.
struct WindowContent {
    view: AnyView,
    layout_tracker: Option<window_layout::TopLevelTracker>,
    _layout_subs: Vec<Subscription>,
}

impl Render for WindowContent {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.clone();
        // The close button follows Close Window: a project asks first.
        let close = move |window: &mut Window, cx: &mut App| {
            close_document_window(view.clone(), window, cx);
        };
        window_frame::frame(self.view.clone(), close, window, cx)
    }
}

// A titlebar callback may still refer to the previous rendered content.
fn close_document_window(view: AnyView, window: &mut Window, cx: &mut App) {
    if window_content_id(window, cx) != Some(view.entity_id()) {
        return;
    }
    if let Ok(shell) = view.clone().downcast::<Workbench>() {
        shell.update(cx, |shell, cx| shell.close(window, cx));
    } else if let Ok(welcome) = view.downcast::<welcome::Welcome>()
        && welcome.update(cx, |_, cx| welcome::Welcome::accepts_action(window, cx))
    {
        window.remove_window();
    }
}

#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
fn document_content<V: Render>(view: Entity<V>, cx: &mut App) -> Entity<WindowContent> {
    cx.new(|_| WindowContent {
        view: view.into(),
        layout_tracker: None,
        _layout_subs: Vec::new(),
    })
}

fn tracked_document_content<V: Render>(
    view: Entity<V>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<WindowContent> {
    cx.new(|cx| {
        let tracker = window_layout::TopLevelTracker::new(
            window_layout::WindowKey::Main,
            window_layout::bounds::DEFAULT_MAIN_SIZE,
            window_layout::bounds::MIN_MAIN_SIZE,
            window,
            cx,
        );
        let subs = vec![
            cx.observe_window_bounds(window, |this: &mut WindowContent, window, cx| {
                if let Some(tracker) = &mut this.layout_tracker {
                    tracker.on_geometry_changed(window, cx);
                }
            }),
            cx.observe_window_display(window, |this: &mut WindowContent, window, cx| {
                if let Some(tracker) = &mut this.layout_tracker {
                    tracker.on_geometry_changed(window, cx);
                }
            }),
            cx.observe_global_in::<window_layout::ResetRevision>(
                window,
                |this: &mut WindowContent, window, cx| {
                    if let Some(tracker) = &mut this.layout_tracker {
                        tracker.on_reset(window, cx);
                    }
                },
            ),
        ];
        WindowContent {
            view: view.into(),
            layout_tracker: Some(tracker),
            _layout_subs: subs,
        }
    })
}

fn window_content(root: &gpui::component::Root, cx: &App) -> AnyView {
    let view = root.view().clone();
    match view.clone().downcast::<WindowContent>() {
        Ok(host) => host.read(cx).view.clone(),
        Err(_) => view, // Floating tool windows own their view directly.
    }
}

fn replace_project(project: project::ProjectEditor, window: &mut Window, cx: &mut App) {
    let next = cx.new(|cx| Workbench::new(Input::from(project), window, cx));
    replace_document_content(next.into(), window, cx);
}

fn return_to_welcome(window: &mut Window, cx: &mut App) {
    window.set_document_path(None);
    window.set_window_edited(false);
    let next = cx.new(|cx| welcome::Welcome::new(window, cx));
    replace_document_content(next.into(), window, cx);
}

fn replace_document_content(next: AnyView, window: &mut Window, cx: &mut App) {
    let host = window
        .root::<gpui::component::Root>()
        .flatten()
        .and_then(|root| {
            root.read(cx)
                .view()
                .clone()
                .downcast::<WindowContent>()
                .ok()
        })
        .expect("document windows own a persistent content host");
    let retired = host.update(cx, |host, cx| {
        let retired = std::mem::replace(&mut host.view, next);
        cx.notify();
        retired
    });
    if let Ok(retired) = retired.downcast::<Workbench>() {
        // Revert can replace the content from inside an update of the old Workbench.
        cx.defer(move |cx| {
            retired.update(cx, |retired, cx| {
                retired.retire_project(cx.entity_id(), cx);
            });
        });
    }
}
fn window_content_id(window: &Window, cx: &App) -> Option<EntityId> {
    window
        .root::<gpui::component::Root>()
        .flatten()
        .map(|root| window_content(root.read(cx), cx).entity_id())
}

fn open_app_window<V: Render>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let saved = window_layout::window_entry(window_layout::WindowKey::Main, cx);
    let (window_bounds, display_id) = window_layout::bounds::restore_window_bounds(
        saved.as_ref(),
        window_layout::bounds::DEFAULT_MAIN_SIZE,
        window_layout::bounds::MIN_MAIN_SIZE,
        None,
        cx,
    );
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions::default()),
        window_bounds: Some(window_bounds),
        display_id,
        window_min_size: Some(size(
            px(window_layout::bounds::MIN_MAIN_SIZE[0]),
            px(window_layout::bounds::MIN_MAIN_SIZE[1]),
        )),
        ..Default::default()
    };
    gpui::open_window(options, cx, move |window, cx| {
        let view = build(window, cx);
        #[cfg(target_os = "macos")]
        macos::guard(Some(cx.to_async()));
        tracked_document_content(view, window, cx)
    })
    .detach_and_log_err(cx);
}

fn open_workbench(input: Input, cx: &mut App) {
    open_app_window(cx, move |window, cx| {
        cx.new(|cx| Workbench::new(input, window, cx))
    });
}

fn main() -> std::io::Result<()> {
    #[cfg(all(feature = "visual-audit", target_os = "macos"))]
    if workbench::visual_audit::run_if_requested()? {
        return Ok(());
    }
    #[cfg(all(
        target_os = "macos",
        feature = "physical-midi",
        target_arch = "aarch64"
    ))]
    if blue_host::midi::run_input_worker()? {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    macos::install()?;
    #[cfg(feature = "zoom-probe")]
    if zoom_probe::run_if_requested()? {
        return Ok(());
    }
    let input = startup_input(std::env::args_os().skip(1))?;
    gpui::application()
        // The last-window observer waits for render workers to clean up.
        // Platform auto-quit could otherwise interrupt an in-flight write.
        .with_quit_mode(gpui::QuitMode::Explicit)
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            configure(cx);
            zoom::preferences::migrate_legacy();
            preference_warnings::install(cx);
            let zoom = zoom::preferences::Preferences::open(preference_warnings::Reporter::get(cx));
            zoom::install(cx, Some(zoom));
            recents::install(cx);
            recovery::install(cx);
            settings::install(cx);
            workbench::install_opcode_scan(cx);
            window_layout::install(cx);
            workbench::preferences::install(cx);
            controls::start_saved(cx);
            cx.on_window_closed(|cx, id| {
                window_frame::forget_title(id, cx);
                if cx.windows().is_empty() {
                    workbench::offline::quit(cx);
                }
            })
            .detach();
            match input {
                Some(input) => open_workbench(input, cx),
                None => open_app_window(cx, |window, cx| {
                    let welcome = cx.new(|cx| welcome::Welcome::new(window, cx));
                    recovery::discover(None, welcome.entity_id(), window, cx);
                    welcome
                }),
            }
            cx.activate(true);
        });
    Ok(())
}
