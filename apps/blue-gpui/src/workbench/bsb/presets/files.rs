//! One transfer per surface, bound to the originating manager, frame and revision.
//! The native picker holds the workbench lock until it answers. Disk work runs
//! on the background executor and stale staging is discarded there.
#[cfg(test)]
mod tests;

use super::{
    super::{Binding, BsbSurface, Workbench},
    manager::Manager,
};
use crate::{atomic_file, window_content_id, workbench::files::alert};
use blue_data::project::{BsbEdit, BsbPresetEdit};
use gpui_kit::{component::WindowExt, *};
use std::{
    fs,
    future::Future,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};
use tempfile::NamedTempFile;

// Allow room for XML escaping and markup beyond the model's 24 MiB
// expanded-value budget while bounding reads of external files.
const MAX_PRESET_BYTES: u64 = 192 * 1024 * 1024;

pub(in super::super) struct Request {
    owner: WeakEntity<Workbench>,
    manager: WeakEntity<Manager>,
    binding: Binding,
    host: AnyWindowHandle,
    root: EntityId,
}

impl Request {
    fn capture(surface: &BsbSurface, window: &Window, cx: &App) -> Option<Self> {
        let owner = surface.owner.upgrade()?;
        let binding = surface.binding.clone()?;
        if owner.read(cx).picking
            || surface.file_pick.is_some()
            || surface.preset_file.is_some()
            || !surface.current(&binding, window, cx)
        {
            return None;
        }
        Some(Self {
            owner: owner.downgrade(),
            manager: surface.preset_manager.clone()?,
            binding,
            host: window.window_handle(),
            root: window_content_id(window, cx)?,
        })
    }

    fn with_current<T>(
        self: &Rc<Self>,
        source: &WeakEntity<BsbSurface>,
        cx: &mut AsyncApp,
        apply: impl FnOnce(&mut BsbSurface, &mut Window, &mut Context<BsbSurface>) -> T,
    ) -> Option<T> {
        self.host
            .update(cx, |_, window, cx| {
                source.update(cx, |surface, cx| {
                    let current = surface
                        .preset_file
                        .as_ref()
                        .is_some_and(|request| Rc::ptr_eq(request, self))
                        && self.current(surface, window, cx);
                    current.then(|| apply(surface, window, cx))
                })
            })
            .ok()?
            .ok()
            .flatten()
    }

    fn current(&self, surface: &BsbSurface, window: &mut Window, cx: &mut App) -> bool {
        window.window_handle() == self.host
            && window_content_id(window, cx) == Some(self.root)
            && surface.preset_manager.as_ref() == Some(&self.manager)
            && surface.current(&self.binding, window, cx)
            && window.has_active_dialog(cx)
            && self
                .manager
                .upgrade()
                .is_some_and(|manager| manager.read(cx).accepts_file_completion(window, cx))
    }
}

enum FileAction {
    Import { parent: Vec<usize> },
    Export { xml: String },
}

enum Prepared {
    Import { parent: Vec<usize>, xml: String },
    Export(StagedExport),
}

impl FileAction {
    fn prepare(self, path: PathBuf) -> Result<Prepared, String> {
        match self {
            Self::Import { parent } => Ok(Prepared::Import {
                parent,
                xml: read_preset(&path)?,
            }),
            Self::Export { xml } => Ok(Prepared::Export(StagedExport::prepare(path, &xml)?)),
        }
    }
}

impl BsbSurface {
    pub(super) fn import_presets(
        &mut self,
        parent: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = Request::capture(self, window, cx) else {
            return;
        };
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Presets (.preset)".into()),
        });
        self.run_preset_file(
            request,
            async move {
                let paths = picker
                    .await
                    .map_err(|error| error.to_string())?
                    .map_err(|error| error.to_string())?;
                Ok(paths.and_then(|mut paths| (paths.len() == 1).then(|| paths.remove(0))))
            },
            FileAction::Import { parent },
            cx,
        );
    }

    pub(super) fn export_preset(
        &mut self,
        path: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = Request::capture(self, window, cx) else {
            return;
        };
        let project = self.project.read(cx);
        let Some(history) = project.history() else {
            return;
        };
        let xml = match history
            .document()
            .export_bsb_preset(&request.binding.target, &path)
        {
            Ok(xml) => xml,
            Err(error) => {
                alert(&format!("Failed to export presets: {error}"), window, cx);
                return;
            }
        };
        let name = self
            .interface
            .as_ref()
            .and_then(|interface| interface.preset_tree.as_ref())
            .and_then(|root| {
                path.iter()
                    .try_fold(root, |node, &index| node.children.get(index))
            })
            .map_or("", |node| node.name.as_str());
        let directory = project
            .directory()
            .map(Path::to_path_buf)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let picker = cx.prompt_for_new_path(&directory, Some(&suggested_name(name)));
        self.run_preset_file(
            request,
            async move {
                picker
                    .await
                    .map_err(|error| error.to_string())?
                    .map_err(|error| error.to_string())
            },
            FileAction::Export { xml },
            cx,
        );
    }

    fn run_preset_file(
        &mut self,
        request: Request,
        picker: impl Future<Output = Result<Option<PathBuf>, String>> + 'static,
        action: FileAction,
        cx: &mut Context<Self>,
    ) {
        let label = match &action {
            FileAction::Import { .. } => "Failed to import presets",
            FileAction::Export { .. } => "Failed to export presets",
        };
        let _ = request.owner.update(cx, |owner, cx| {
            owner.picking = true;
            cx.notify();
        });
        let request = Rc::new(request);
        self.preset_file = Some(request.clone());
        let executor = cx.background_executor().clone();
        cx.spawn(async move |source, cx| {
            let choice = picker.await;
            // Release the shared native-picker lock once the picker is gone.
            // The request remains exclusive on this surface until it settles.
            let _ = request.owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            let result = match choice {
                Ok(Some(path)) if request.with_current(&source, cx, |_, _, _| ()).is_some() => {
                    executor.spawn(async move { action.prepare(path) }).await
                }
                Ok(_) => {
                    release_request(&source, &request, cx);
                    return;
                }
                Err(error) => Err(error),
            };
            match result {
                Ok(Prepared::Import { parent, xml }) => {
                    let edit = BsbEdit::Presets {
                        edit: BsbPresetEdit::Import {
                            parent,
                            xml,
                            seed: super::fresh_id(),
                        },
                    };
                    let _ = request.with_current(&source, cx, |surface, window, cx| {
                        surface.submit(&request.binding, edit, window, cx);
                    });
                }
                Ok(Prepared::Export(staged)) => {
                    let publish = request.with_current(&source, cx, |_, _, _| ()).is_some();
                    let result = executor
                        .spawn(async move {
                            if publish {
                                staged.publish()
                            } else {
                                drop(staged);
                                Ok(())
                            }
                        })
                        .await;
                    if let Err(error) = result {
                        let _ = request.with_current(&source, cx, |_, window, cx| {
                            alert(&format!("{label}: {error}"), window, cx);
                        });
                    }
                }
                Err(error) => {
                    let _ = request.with_current(&source, cx, |_, window, cx| {
                        alert(&format!("{label}: {error}"), window, cx);
                    });
                }
            }
            release_request(&source, &request, cx);
        })
        .detach();
    }
}

fn release_request(source: &WeakEntity<BsbSurface>, request: &Rc<Request>, cx: &mut AsyncApp) {
    let _ = source.update(cx, |surface, _| {
        if surface
            .preset_file
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, request))
        {
            surface.preset_file = None;
        }
    });
}

fn has_preset_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("preset"))
}

fn read_preset(path: &Path) -> Result<String, String> {
    if !path.is_absolute() || !has_preset_extension(path) {
        return Err("Choose a file with a .preset extension.".into());
    }
    let read_error = |error| format!("Cannot read {}: {error}", path.display());
    let metadata = path.metadata().map_err(read_error)?;
    let bytes = read_preset_bytes(path, &metadata).map_err(read_error)?;
    String::from_utf8(bytes).map_err(|_| "The preset file must be UTF-8 text.".into())
}

fn read_preset_bytes(path: &Path, metadata: &fs::Metadata) -> io::Result<Vec<u8>> {
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a regular preset file.",
        ));
    }
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, "Preset file exceeds 192 MiB.");
    if metadata.len() > MAX_PRESET_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_PRESET_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PRESET_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

fn suggested_name(name: &str) -> String {
    let safe: String = name
        .trim()
        .chars()
        .map(|character| {
            if "\\/:*?\"<>|".contains(character) || character.is_control() {
                '_'
            } else {
                character
            }
        })
        .collect();
    let stem = if safe.is_empty() { "presets" } else { &safe };
    format!("{stem}.preset")
}

#[derive(PartialEq, Eq)]
struct ExistingPreset {
    bytes: Vec<u8>,
    modified: Option<SystemTime>,
    permissions: fs::Permissions,
}

impl ExistingPreset {
    fn read(path: &Path) -> io::Result<Option<Self>> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let permissions = metadata.permissions();
        if permissions.readonly() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Expected a writable preset file.",
            ));
        }
        Ok(Some(Self {
            bytes: read_preset_bytes(path, &metadata)?,
            modified: metadata.modified().ok(),
            permissions,
        }))
    }
}

struct StagedExport {
    path: PathBuf,
    file: NamedTempFile,
    existing: Option<ExistingPreset>,
}

impl StagedExport {
    fn prepare(mut path: PathBuf, xml: &str) -> Result<Self, String> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err("Choose a destination for the preset file.".into());
        }
        let exact_choice = has_preset_extension(&path);
        if !exact_choice {
            let mut name = path.into_os_string();
            name.push(".preset");
            path = PathBuf::from(name);
        }
        // The picker can only confirm replacement of the path it returned.
        let existing = if exact_choice {
            ExistingPreset::read(&path)
                .map_err(|error| format!("Cannot check {}: {error}", path.display()))?
        } else {
            None
        };
        let file = atomic_file::stage(&path, |file| {
            file.write_all(xml.as_bytes())?;
            if let Some(existing) = &existing {
                file.set_permissions(existing.permissions.clone())?;
            }
            Ok(())
        })
        .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
        Ok(Self {
            path,
            file,
            existing,
        })
    }

    fn publish(self) -> Result<(), String> {
        let path = &self.path;
        let write_error = |error| format!("Cannot write {}: {error}", path.display());
        if let Some(existing) = self.existing {
            // Like project saves, recheck after staging and immediately before
            // rename. A portable compare-and-replace is unavailable here.
            let current = ExistingPreset::read(path).map_err(write_error)?;
            if current.as_ref() != Some(&existing) {
                return Err(format!(
                    "{} changed while exporting. Choose a destination again.",
                    path.display()
                ));
            }
            self.file
                .persist(path)
                .map(drop)
                .map_err(|error| write_error(error.error))
        } else {
            self.file.persist_noclobber(path).map(drop).map_err(|error| {
                if error.error.kind() == io::ErrorKind::AlreadyExists {
                    format!(
                        "{} already exists. To replace it, explicitly select that file in the save dialog.",
                        path.display()
                    )
                } else {
                    write_error(error.error)
                }
            })
        }
    }
}
