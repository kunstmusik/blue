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
mod launch;
mod layout_storage;
mod lifecycle;
#[cfg(target_os = "macos")]
mod macos;
mod menus;
mod panels;
mod preference_warnings;
mod project;
mod prompt;
mod recents;
mod recovery;
mod script_highlighting;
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
#[cfg(test)]
use launch::{parse_input, startup_input};
use std::path::{Path, PathBuf};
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
        PreviousProject,
        NextProject,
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
    let [new, open, close, save, save_as, stage_opcode, undo, redo] = if cfg!(target_os = "macos") {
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
        KeyBinding::new(stage_opcode, ApplyProject, Some("EffectOpcode")),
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
            if let Some(active) = cx.active_window() {
                _ = active.update(cx, |_, window, cx| {
                    workbench::files::open_projects(vec![path], window, cx)
                });
            } else {
                alert_active_or_log("Open a Blue window before choosing a recent project.", cx);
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
    if !path.metadata()?.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Expected a regular CSD file",
        ));
    }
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

fn configure(cx: &mut App) {
    workbench::offline::install(cx);
    gpui::init(cx);
    prompt::guard_keys(cx);
    csound::register();
    Theme::change(ThemeMode::Dark, None, cx);
    fonts::install(cx);
    style::apply_theme(cx);
    style::text_selection::install(cx);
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
        Workbench::dismiss_load_warning(window, cx);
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
    open_app_window_task(cx, build).detach_and_log_err(cx);
}

fn open_app_window_task<V: Render>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<(AnyWindowHandle, Entity<WindowContent>)>> {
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
}

fn open_workbench(input: Input, cx: &mut App) {
    open_app_window(cx, move |window, cx| {
        cx.new(|cx| Workbench::new(input, window, cx))
    });
}

fn launch_welcome(
    backups: Vec<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<welcome::Welcome> {
    let welcome = cx.new(|cx| welcome::Welcome::new(window, cx));
    let owner = welcome.entity_id();
    if backups.is_empty() {
        recovery::discover(None, owner, window, cx);
        return welcome;
    }
    recovery::discover_then(None, false, owner, window, cx, move |window, cx| {
        if window_content_id(window, cx) == Some(owner) {
            workbench::files::open_projects(backups, window, cx);
        }
    });
    welcome
}

fn main() -> std::io::Result<()> {
    if std::env::args_os().skip(1).eq(["--blue-package-probe"]) {
        println!("blue-package-probe-v1");
        return Ok(());
    }
    if project::package_verification::run_if_requested()? {
        return Ok(());
    }
    #[cfg(all(feature = "visual-audit", target_os = "macos"))]
    if workbench::visual_audit::run_if_requested()? {
        return Ok(());
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if blue_host::midi::run_input_worker()? {
        return Ok(());
    }
    #[cfg(feature = "zoom-probe")]
    if zoom_probe::run_if_requested()? {
        return Ok(());
    }
    let Some(inputs) = launch::prepare(std::env::args_os().skip(1))? else {
        return Ok(());
    };
    about::log_startup(std::io::stderr().lock());
    #[cfg(target_os = "macos")]
    macos::install()?;
    // On Linux GPUI consumes WAYLAND_SOCKET during construction, before
    // any Blue watchdog thread can access the process environment.
    let application = gpui::application();
    #[cfg(unix)]
    let _signals = lifecycle::signals::install()?;
    application
        // The last-window observer waits for render workers to clean up.
        // Platform auto-quit could otherwise interrupt an in-flight write.
        .with_quit_mode(gpui::QuitMode::Explicit)
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            #[cfg(target_os = "linux")]
            if let Err(error) = lifecycle::require_display(cx.compositor_name()) {
                eprintln!("{error}");
                std::process::exit(1);
            }
            configure(cx);
            #[cfg(target_os = "linux")]
            prompt::install(cx);
            zoom::preferences::migrate_legacy();
            preference_warnings::install(cx);
            let zoom = zoom::preferences::Preferences::open(preference_warnings::Reporter::get(cx));
            zoom::install(cx, Some(zoom));
            recents::install(cx);
            recovery::install(cx);
            settings::install(cx);
            workbench::install_midi(cx);
            workbench::install_opcode_scan(cx);
            window_layout::install(cx);
            workbench::preferences::install(cx);
            lifecycle::install(cx);
            cx.on_window_closed(|cx, id| {
                window_frame::forget_title(id, cx);
                if cx.windows().is_empty() {
                    workbench::offline::quit(cx);
                }
            })
            .detach();
            launch::present(inputs, cx);
            cx.activate(true);
        });
    Ok(())
}
