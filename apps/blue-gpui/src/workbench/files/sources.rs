use crate::{project::ProjectSession, style::unit, window_content_id};
use blue_data::project::{CsoundScoreImport, import_csd, import_orc_sco};
use gpui_kit::{
    component::{WindowExt, button::Button},
    *,
};
use std::{
    cell::Cell,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
};

pub(crate) enum Request {
    Csd,
    OrcSco,
    Examples,
    Example(Example),
}

pub(crate) enum Prepared {
    Project(Box<ProjectSession>),
    Examples(Vec<Example>),
}

#[derive(Clone)]
pub(crate) struct Example {
    label: String,
    path: PathBuf,
    protected_root: PathBuf,
}

// Keep unsafe or oversized input out of the parser, and accept no writes or
// execution from source text. Relative paths are resolved only at runtime.
const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;
const EXAMPLE_CATALOG: &str = include_str!("../../../assets/examples.txt");

pub(crate) fn open_source(
    request: Request,
    project_folder: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
    finished: impl FnOnce(Result<Option<Prepared>, String>, &mut Window, &mut App) + 'static,
) {
    let owner = window_content_id(window, cx);
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            let result = match request {
                Request::Examples => executor
                    .spawn(async { examples().map(Prepared::Examples) })
                    .await
                    .map(Some),
                Request::Example(example) => executor
                    .spawn(async move {
                        let source = read_text(&example.path)?;
                        let directory = directory(&example.path)?;
                        let project = ProjectSession::from_example(
                            source,
                            directory,
                            example.protected_root,
                        )?;
                        Ok(Prepared::Project(Box::new(project)))
                    })
                    .await
                    .map(Some),
                Request::Csd | Request::OrcSco => {
                    import(request, owner, project_folder, &executor, cx).await
                }
            };
            _ = cx.update(|window, cx| {
                if window_content_id(window, cx) == owner {
                    finished(result, window, cx);
                }
            });
        })
        .detach();
}

async fn import(
    request: Request,
    owner: Option<EntityId>,
    project_folder: Option<PathBuf>,
    executor: &BackgroundExecutor,
    cx: &mut AsyncWindowContext,
) -> Result<Option<Prepared>, String> {
    let paired = matches!(request, Request::OrcSco);
    let (spec, extension) = if paired {
        (crate::file_dialog::specs::IMPORT_ORC, "orc")
    } else {
        (crate::file_dialog::specs::IMPORT_CSD, "csd")
    };
    let Some(source) = choose(owner, spec, project_folder.clone(), extension, cx).await? else {
        return Ok(None);
    };
    let score = if paired {
        let Some(score) = choose(
            owner,
            crate::file_dialog::specs::IMPORT_SCO,
            project_folder,
            "sco",
            cx,
        )
        .await?
        else {
            return Ok(None);
        };
        Some(score)
    } else {
        None
    };
    let reply = cx
        .update(|window, cx| {
            (window_content_id(window, cx) == owner).then(|| {
                window.prompt(
                    PromptLevel::Info,
                    "Csound Import Method",
                    Some("Choose how to import the score. Project settings control playback and rendering."),
                    &[
                        "Global Score",
                        "Single SoundObject",
                        "SoundObject per Instrument",
                        "Cancel",
                    ],
                    cx,
                )
            })
        })
        .map_err(|error| error.to_string())?;
    let Some(reply) = reply else {
        return Ok(None);
    };
    let mode = match reply.await {
        Ok(0) => CsoundScoreImport::Global,
        Ok(1) => CsoundScoreImport::SingleObject,
        Ok(2) => CsoundScoreImport::PerInstrument,
        _ => return Ok(None),
    };
    let (prepared, has_options) = executor
        .spawn(async move { convert(&source, score.as_deref(), mode) })
        .await?;
    if has_options {
        let reply = cx
            .update(|window, cx| {
                (window_content_id(window, cx) == owner).then(|| {
                    window.prompt(
                        PromptLevel::Warning,
                        "Csound Options",
                        Some("The source contains CsOptions. Review the new project's playback and render settings before using it."),
                        &["Open Project", "Cancel"],
                        cx,
                    )
                })
            })
            .map_err(|error| error.to_string())?;
        let Some(reply) = reply else {
            return Ok(None);
        };
        if !matches!(reply.await, Ok(0)) {
            return Ok(None);
        }
    }
    Ok(Some(prepared))
}

async fn choose(
    owner: Option<EntityId>,
    spec: crate::file_dialog::Spec,
    project_folder: Option<PathBuf>,
    extension: &'static str,
    cx: &mut AsyncWindowContext,
) -> Result<Option<PathBuf>, String> {
    let chosen = cx
        .update(|window, cx| {
            (window_content_id(window, cx) == owner).then(|| {
                crate::file_dialog::open_paths(
                    spec.request().project_folder(project_folder),
                    window,
                    cx,
                )
            })
        })
        .map_err(|error| error.to_string())?;
    let Some(chosen) = chosen else {
        return Ok(None);
    };
    let paths = chosen.await.map_err(|error| error.to_string())?;
    let Some(path) = paths.and_then(|mut paths| paths.pop()) else {
        return Ok(None);
    };
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Choose a .{extension} file."));
    }
    Ok(Some(path))
}

fn convert(
    source: &Path,
    score: Option<&Path>,
    mode: CsoundScoreImport,
) -> Result<(Prepared, bool), String> {
    let title = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(['\r', '\n'], " ");
    let source_text = read_text(source)?;
    let (xml, has_options) = if let Some(score) = score {
        if directory(source)? != directory(score)? {
            return Err("Choose an ORC and SCO from the same folder so relative paths have one source directory.".into());
        }
        let score_text = read_text(score)?;
        (
            import_orc_sco(&source_text, &score_text, &title, mode)?,
            false,
        )
    } else {
        let result = import_csd(&source_text, &title, mode)?;
        (result.xml, result.has_options)
    };
    Ok((prepare_project(xml, source)?, has_options))
}

fn prepare_project(xml: String, source: &Path) -> Result<Prepared, String> {
    let session = ProjectSession::from_source(xml, directory(source)?)?;
    Ok(Prepared::Project(Box::new(session)))
}

fn directory(path: &Path) -> Result<PathBuf, String> {
    path.parent()
        .ok_or("The source file has no parent directory.")?
        .canonicalize()
        .map_err(|error| format!("Could not resolve {}: {error}", path.display()))
}

fn read_text(path: &Path) -> Result<String, String> {
    let read = || -> std::io::Result<String> {
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() || metadata.len() > MAX_SOURCE_BYTES {
            return Err(std::io::Error::other(
                "Expected a regular text file up to 16 MiB",
            ));
        }
        let mut text = String::new();
        File::open(path)?
            .take(MAX_SOURCE_BYTES + 1)
            .read_to_string(&mut text)?;
        if text.len() as u64 > MAX_SOURCE_BYTES {
            return Err(std::io::Error::other("The file exceeds 16 MiB"));
        }
        Ok(text)
    };
    read().map_err(|error| format!("Could not read {}: {error}", path.display()))
}

fn examples() -> Result<Vec<Example>, String> {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.parent()?.parent()?.join("Resources/examples")));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let root = bundled
        .filter(|path| path.is_dir())
        .or_else(|| source.is_dir().then_some(source))
        .ok_or("No bundled Blue examples were found.")?
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let protected_root = root
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .unwrap_or(&root)
        .to_path_buf();
    EXAMPLE_CATALOG
        .lines()
        .filter(|name| name.ends_with(".blue"))
        .map(|label| {
            let path = root.join(label);
            if !fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                return Err(format!(
                    "Could not find the factory example {}.",
                    path.display()
                ));
            }
            Ok(Example {
                label: label.to_owned(),
                path,
                protected_root: protected_root.clone(),
            })
        })
        .collect()
}

pub(crate) fn show_examples(
    examples: Vec<Example>,
    window: &mut Window,
    cx: &mut App,
    chosen: impl Fn(Example, &mut Window, &mut App) + 'static,
) {
    let examples = Rc::new(examples);
    let chosen = Rc::new(chosen);
    let open = Rc::new(Cell::new(None));
    let dialog_id = open.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let viewport = window.viewport_size();
        let list = examples.iter().enumerate().map(|(index, example)| {
            let chosen = chosen.clone();
            let example = example.clone();
            let open = open.clone();
            Button::new(("open-example", index))
                .label(example.label.clone())
                .on_click(move |_, window, cx| {
                    let Some(id) = open.take() else {
                        return;
                    };
                    window.close_dialog_by_id(id, cx);
                    window.defer(cx, {
                        let example = example.clone();
                        let chosen = chosen.clone();
                        move |window, cx| chosen(example, window, cx)
                    });
                })
        });
        let closed = open.clone();
        dialog
            .title("Open Example Project")
            .centered()
            .w((viewport.width * 0.8).min(unit(480.).to_pixels(window.rem_size())))
            .on_ok(|_, _, _| false)
            .on_close(move |_, _, _| closed.set(None))
            .child(div().child("Open an editable copy of an example project."))
            .child(
                div()
                    .id("example-project-list")
                    .max_h(crate::window_frame::dialog_height(
                        viewport.height * 0.55,
                        unit(120.),
                        window,
                    ))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .children(list),
            )
    });
    dialog_id.set(Some(id));
}
