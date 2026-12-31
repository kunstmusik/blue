//! A native picker and its file work belong to one project prompt. Keep the
//! clicked row as the anchor even when it differs from the editor selection.
use super::{ArrangementEdit, Orchestra, Scope};
use crate::{atomic_file, workbench::files::alert};
use gpui_kit::*;
use std::{
    fs::{self, File},
    future::Future,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

// Same external resource budget as the preset and UDO pickers.
const MAX_BYTES: u64 = 192 * 1024 * 1024;

enum Prepared {
    Import(String),
    Export(Export),
}

#[derive(PartialEq, Eq)]
struct Stamp {
    permissions: fs::Permissions,
    modified: std::time::SystemTime,
    size: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    #[cfg(windows)]
    identity: blue_host::engine::WindowsPathIdentity,
}

impl Stamp {
    fn read(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(windows)]
        let (identity, metadata) = blue_host::engine::WindowsPathIdentity::pin(path)?;
        #[cfg(not(windows))]
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err(io::Error::other(
                "Choose a writable regular instrument file.",
            ));
        }
        Ok(Self {
            permissions: metadata.permissions(),
            modified: metadata.modified()?,
            size: metadata.len(),
            #[cfg(windows)]
            identity,
            #[cfg(unix)]
            identity: (
                metadata.dev(),
                metadata.ino(),
                metadata.ctime(),
                metadata.ctime_nsec(),
            ),
        })
    }
}

struct Export {
    file: atomic_file::OwnedStage,
    path: PathBuf,
    previous: Option<(Stamp, String)>,
}

impl Export {
    fn stage(mut path: PathBuf, xml: &str) -> io::Result<Self> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(io::Error::other("Choose a destination for the instrument."));
        }
        let exact = has_extension(&path);
        if !exact {
            path.as_mut_os_string().push(".binstr");
        }
        if xml.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("Instrument exceeds 192 MiB."));
        }
        // An implicit extension must never authorize replacing another file.
        let previous = match Stamp::read(&path) {
            Ok(stamp) if exact => Some((stamp, read_xml(&path)?)),
            Ok(_) => {
                return Err(io::Error::other(
                    "The .binstr destination exists. Select that file explicitly.",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let file = atomic_file::OwnedStage::new(&path, |f| {
            f.write_all(xml.as_bytes())?;
            if let Some((stamp, _)) = &previous {
                f.set_permissions(stamp.permissions.clone())?;
            }
            Ok(())
        })?;
        Ok(Self {
            file,
            path,
            previous,
        })
    }

    // Compare the contents off the UI thread after explicit confirmation.
    fn verify(mut self) -> io::Result<Self> {
        if let Some((stamp, before)) = &mut self.previous {
            if Stamp::read(&self.path)? != *stamp || read_xml(&self.path)? != *before {
                return Err(io::Error::other("Destination changed. Export again."));
            }
            *before = String::new();
        }
        Ok(self)
    }

    fn publish(self) -> io::Result<()> {
        if let Some((stamp, _)) = self.previous {
            // Check for changes since the worker comparison immediately before rename.
            if Stamp::read(&self.path)? != stamp {
                return Err(io::Error::other("Destination changed. Export again."));
            }
            // MoveFileEx requires a closed destination. Release our own
            // identity pin only after comparing the worker's stamp.
            #[cfg(windows)]
            drop(stamp);
            self.file.replace_export(&self.path)?;
        } else {
            self.file.persist_noclobber(&self.path)?;
        }
        Ok(())
    }
}

fn has_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("binstr"))
}

fn read_xml(path: &Path) -> io::Result<String> {
    if !has_extension(path) || !path.is_file() {
        return Err(io::Error::other("Choose a .binstr instrument file."));
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err(io::Error::other(
            "Expected an instrument file of at most 192 MiB.",
        ));
    }
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Instrument exceeds 192 MiB."));
    }
    Ok(text)
}

impl Orchestra {
    pub(super) fn pick_instrument_file(
        &self,
        scope: &Scope,
        target: &str,
        import: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || !self.copy_ready(target, cx) {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).picking {
            return;
        }
        let project = self.project.read(cx);
        let selected = project.selected_instrument().map(str::to_owned);
        let export = if import {
            None
        } else {
            let Some(history) = project.history() else {
                return;
            };
            match history.document().copy_library_instrument(target) {
                Ok(value) => Some(value),
                Err(error) => return alert(&error.to_string(), window, cx),
            }
        };
        let project_folder = project.directory().map(Path::to_path_buf);
        let directory = project_folder
            .clone()
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let Some(prompt) = self
            .project
            .update(cx, |project, cx| project.begin_prompt(cx))
        else {
            return;
        };
        let scope = scope.clone();
        let target = target.to_owned();
        let project = self.project.downgrade();
        owner.update(cx, |owner, cx| {
            owner.picking = true;
            cx.notify();
        });
        let owner = owner.downgrade();
        let picker = pick(import, directory, project_folder, window, cx);
        let worker = cx.background_executor().clone();
        cx.spawn(async move |source, cx| {
            let chosen = picker.await;
            let _ = owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            let result = match chosen {
                Ok(Some(path)) => worker
                    .spawn(async move {
                        match export {
                            Some(value) => Export::stage(path, value.xml()).map(Prepared::Export),
                            None => read_xml(&path).map(Prepared::Import),
                        }
                        .map_err(|error| error.to_string())
                    })
                    .await
                    .map(Some),
                other => other.map(|_| None),
            };
            let approved = if let Ok(Some(Prepared::Export(file))) = &result
                && file.previous.is_some()
            {
                let message = format!("Replace {}?", file.path.display());
                let reply = scope.window.update(cx, |_, window, cx| {
                    let panel = source.upgrade()?;
                    scope.current(panel.read(cx), window, cx).then(|| {
                        window.prompt(
                            PromptLevel::Warning,
                            "Export Instrument",
                            Some(&message),
                            &["Cancel", "Replace"],
                            cx,
                        )
                    })
                });
                match reply {
                    Ok(Some(answer)) => matches!(answer.await, Ok(1)),
                    _ => false,
                }
            } else {
                true
            };
            let result = match result {
                Ok(Some(Prepared::Export(file))) if approved => {
                    worker
                        .spawn(async move {
                            file.verify()
                                .map(|file| Some(Prepared::Export(file)))
                                .map_err(|error| error.to_string())
                        })
                        .await
                }
                other => other,
            };
            // Always retire the prompt, even if the initiating frame closed.
            let current = project
                .update(cx, |project, cx| project.finish_prompt(prompt, cx))
                .unwrap_or(false);
            if !approved || !current || matches!(result, Ok(None)) {
                return;
            }
            let _ = scope.window.update(cx, |_, window, cx| {
                let _ = source.update(cx, |panel, cx| {
                    if !scope.current(panel, window, cx)
                        || !panel.copy_ready(&target, cx)
                        || panel.project.read(cx).selected_instrument() != selected.as_deref()
                    {
                        return;
                    }
                    match result {
                        Ok(Some(Prepared::Import(xml))) => {
                            cx.emit(scope.operation(ArrangementEdit::ImportInstrument {
                                insert_after: target,
                                xml,
                            }));
                        }
                        Ok(Some(Prepared::Export(file))) => {
                            if let Err(error) = file.publish() {
                                alert(&format!("Cannot export instrument: {error}"), window, cx);
                            }
                        }
                        Err(error) => alert(&format!("Instrument file: {error}"), window, cx),
                        Ok(None) => {}
                    }
                });
            });
        })
        .detach();
    }
}

fn pick(
    import: bool,
    directory: PathBuf,
    project_folder: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    let open = import.then(|| {
        crate::file_dialog::open_paths(
            crate::file_dialog::specs::INSTRUMENT_IMPORT
                .request()
                .project_folder(project_folder),
            window,
            cx,
        )
    });
    let save = (!import).then(|| {
        crate::file_dialog::save_path(
            crate::file_dialog::specs::INSTRUMENT_EXPORT
                .request()
                .starting_folder(Some(directory))
                .suggested_name(Some("default.binstr")),
            window,
            cx,
        )
    });
    async move {
        match (open, save) {
            (Some(picker), _) => picker
                .await
                .map(|paths| {
                    paths.and_then(|mut paths| (paths.len() == 1).then(|| paths.remove(0)))
                })
                .map_err(|e| e.to_string()),
            (_, Some(picker)) => picker.await.map_err(|e| e.to_string()),
            _ => Ok(None),
        }
    }
}
