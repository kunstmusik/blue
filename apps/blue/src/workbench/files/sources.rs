use crate::{project::ProjectSession, window_content_id};
use blue_data::project::{CsoundScoreImport, import_csd, import_orc_sco};
use gpui_kit::*;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use super::examples::{self, PrepareOutcome};

pub(crate) enum Request {
    Csd,
    OrcSco,
}

pub(crate) enum Prepared {
    Project(Box<ProjectSession>),
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct ExampleLibraryOverride {
    pub(crate) bundled: Option<PathBuf>,
    pub(crate) library: PathBuf,
    pub(crate) record: PathBuf,
}

#[cfg(test)]
impl Global for ExampleLibraryOverride {}

#[cfg(test)]
pub(crate) fn set_example_library_override(override_: ExampleLibraryOverride, cx: &mut App) {
    cx.set_global(override_);
}

#[cfg(test)]
struct ExampleLibraryError(String);

#[cfg(test)]
impl Global for ExampleLibraryError {}

#[cfg(test)]
pub(crate) fn set_example_library_error(error: impl Into<String>, cx: &mut App) {
    cx.set_global(ExampleLibraryError(error.into()));
}

fn example_locations(_cx: &App) -> Result<examples::Locations, String> {
    #[cfg(test)]
    if let Some(error) = _cx.try_global::<ExampleLibraryError>() {
        return Err(error.0.clone());
    }
    #[cfg(test)]
    if let Some(override_) = _cx.try_global::<ExampleLibraryOverride>() {
        return Ok(examples::Locations {
            bundled: override_.bundled.clone(),
            library: override_.library.clone(),
            record: override_.record.clone(),
        });
    }
    examples::default_locations()
}

// Keep unsafe or oversized input out of the parser, and accept no writes or
// execution from source text. Relative paths are resolved only at runtime.
const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn open_example(
    window: &mut Window,
    cx: &mut App,
    finished: impl FnOnce(Result<Option<PathBuf>, String>, &mut Window, &mut App) + 'static,
) {
    let owner = window_content_id(window, cx);
    let locations = example_locations(cx);
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            let result = match locations {
                Ok(locations) => choose_example(owner, locations, &executor, cx).await,
                Err(error) => Err(error),
            };
            _ = cx.update(|window, cx| {
                if window_content_id(window, cx) == owner {
                    finished(result, window, cx);
                }
            });
        })
        .detach();
}

async fn choose_example(
    owner: Option<EntityId>,
    locations: examples::Locations,
    executor: &BackgroundExecutor,
    cx: &mut AsyncWindowContext,
) -> Result<Option<PathBuf>, String> {
    let outcome = executor
        .spawn(async move {
            examples::prepare(
                locations.bundled.as_deref(),
                &locations.library,
                &locations.record,
            )
        })
        .await?;
    let library_dir = match outcome {
        PrepareOutcome::Ready(dir) => dir,
        PrepareOutcome::Missing(missing) => {
            let mut buttons = vec![("Cancel", None)];
            let mut detail = format!(
                "Blue could not find {}. If you moved this folder, cancel and put it back.",
                missing.destination().display()
            );
            if let Some(source) = missing.previous_folder() {
                buttons.push(("Restore Previous Examples", Some(examples::Choice::Restore)));
                detail.push_str(&format!("\n\nRestore copies the older examples from {} and leaves the originals in place.", source.display()));
            }
            if missing.can_install() {
                buttons.push(("Install Fresh Examples", Some(examples::Choice::Fresh)));
                detail.push_str("\n\nA fresh installation copies the bundled examples without your previous edits.");
            }
            let labels: Vec<_> = buttons.iter().map(|(label, _)| *label).collect();
            let reply = cx
                .update(|window, cx| {
                    (owner.is_some() && window_content_id(window, cx) == owner).then(|| {
                        window.prompt(
                            PromptLevel::Warning,
                            "Examples Folder Missing",
                            Some(&detail),
                            &labels,
                            cx,
                        )
                    })
                })
                .map_err(|error| error.to_string())?;
            let Some(reply) = reply else { return Ok(None) };
            let Some(choice) = reply.await.ok().and_then(|index| buttons.get(index)?.1) else {
                return Ok(None);
            };
            if !cx
                .update(|window, cx| window_content_id(window, cx) == owner)
                .map_err(|error| error.to_string())?
            {
                return Ok(None);
            }
            let staged = executor.spawn(async move { missing.stage(choice) }).await?;
            // Keep the owner check and the final locked renames in one event.
            // The slow copies, hashes and flushes have already run on the worker.
            let published = cx
                .update(|window, cx| {
                    (window_content_id(window, cx) == owner).then(|| staged.publish())
                })
                .map_err(|error| error.to_string())?;
            let Some(path) = published else {
                return Ok(None);
            };
            path?
        }
        PrepareOutcome::UpdateAvailable(pending) => {
            let reply = cx
                .update(|window, cx| {
                    (window_content_id(window, cx) == owner).then(|| {
                        window.prompt(
                            PromptLevel::Info,
                            "Example Updates Available",
                            Some("The examples bundled with this version of Blue differ from your example library.\n\nUpdate refreshes examples you have not modified. Your edited files, new files, and deletions are always kept."),
                            &["Update Examples", "Keep Current", "Cancel"],
                            cx,
                        )
                    })
                })
                .map_err(|error| error.to_string())?;
            let Some(reply) = reply else {
                return Ok(None);
            };
            match reply.await {
                Ok(0) => {
                    executor
                        .spawn(async move { examples::apply_update(&pending) })
                        .await?
                }
                Ok(1) => {
                    executor
                        .spawn(async move { examples::record_decline(&pending) })
                        .await?
                }
                _ => return Ok(None),
            }
        }
    };
    let chosen = cx
        .update(|window, cx| {
            (window_content_id(window, cx) == owner).then(|| {
                crate::file_dialog::open_paths(
                    crate::file_dialog::specs::EXAMPLE_OPEN
                        .request()
                        .starting_folder(Some(library_dir)),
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
    super::project_path(path, false).map(Some)
}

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
            let result = import(request, owner, project_folder, &executor, cx).await;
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
