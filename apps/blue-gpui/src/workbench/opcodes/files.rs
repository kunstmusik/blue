//! File transfers retain the original opcode command scope across the native
//! picker and the worker. Only the originating panel can accept a reply.
use super::{OpcodeCommand, OpcodePanel, OpcodeSelection};
use crate::{
    atomic_file,
    workbench::{file_drop, files::alert},
};
use blue_data::project::OpcodeDefinition;
use gpui_kit::*;
use std::{
    fs::File,
    future::Future,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

// Use the same finite external-file budget as preset imports. Check the
// bytes read as well as metadata, since the file can grow during the read.
const MAX_BYTES: u64 = 192 * 1024 * 1024;
const TOO_LARGE: &str = "UDO files must be 192 MiB or smaller.";

#[derive(Clone, Copy)]
enum Format {
    Blue,
    Csound,
}

impl Format {
    fn from_csound(csound: bool) -> Self {
        if csound { Self::Csound } else { Self::Blue }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Blue => "blueUDO",
            Self::Csound => "udo",
        }
    }

    fn picker_spec(self, import: bool) -> crate::file_dialog::Spec {
        match (self, import) {
            (Self::Blue, true) => crate::file_dialog::specs::UDO_IMPORT_BLUE,
            (Self::Csound, true) => crate::file_dialog::specs::UDO_IMPORT_CSOUND,
            (Self::Blue, false) => crate::file_dialog::specs::UDO_EXPORT_BLUE,
            (Self::Csound, false) => crate::file_dialog::specs::UDO_EXPORT_CSOUND,
        }
    }

    fn suggested_name(self, name: &str) -> String {
        let stem: String = name
            .trim()
            .chars()
            .map(|ch| {
                if ch.is_control() || "\\/:*?\"<>|".contains(ch) {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        let stem = if stem.is_empty() { "Opcode" } else { &stem };
        format!("{stem}.{}", self.extension())
    }

    fn read(self, path: &Path) -> Result<Vec<OpcodeDefinition>, String> {
        let extensions: &[_] = match self {
            Self::Blue => &["blueUDO"],
            Self::Csound => &["udo", "inc", "orc", "csd"],
        };
        if !path.is_absolute() || !has_extension(path, extensions) {
            return Err(match self {
                Self::Blue => "Choose a .blueUDO file.",
                Self::Csound => "Choose a .udo, .inc, .orc, or .csd file.",
            }
            .into());
        }
        let text =
            read_text(path).map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
        match self {
            Self::Blue => OpcodeDefinition::from_xml(&text).map(|definition| vec![definition]),
            Self::Csound => OpcodeDefinition::parse_csound(&text),
        }
        .map_err(|error| format!("Cannot import {}: {error}", path.display()))
    }

    fn export_path(self, mut path: PathBuf) -> Result<PathBuf, String> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err("Choose a destination for the UDO file.".into());
        }
        let extensions: &[_] = match self {
            Self::Blue => &["blueUDO"],
            Self::Csound => &["udo", "inc"],
        };
        if !has_extension(&path, extensions) {
            let mut suffixed = path.into_os_string();
            suffixed.push(".");
            suffixed.push(self.extension());
            path = suffixed.into();
        }
        Ok(path)
    }
}

pub(super) const DROPPED_UDO_FILES: &[&str] = &["blueUDO", "udo"];

/// The content decides between Blue XML and Csound source.
fn dropped_definitions(path: &Path) -> Result<Vec<OpcodeDefinition>, String> {
    let text = file_drop::read_text(path, DROPPED_UDO_FILES)?;
    if has_extension(path, &["blueUDO"]) || text.trim_start().starts_with('<') {
        OpcodeDefinition::from_xml(&text).map(|definition| vec![definition])
    } else {
        OpcodeDefinition::parse_csound(&text)
    }
    .map_err(|error| error.to_string())
    .map_err(|error| format!("Cannot import {}: {error}", path.display()))
}

enum FileAction {
    Import(Format),
    Export(Format, OpcodeDefinition),
}

enum Prepared {
    Import(Vec<OpcodeDefinition>),
    Export(StagedExport),
}

impl FileAction {
    fn prepare(self, path: PathBuf) -> Result<Prepared, String> {
        match self {
            Self::Import(format) => Ok(Prepared::Import(format.read(&path)?)),
            Self::Export(format, definition) => {
                let path = format.export_path(path)?;
                let text = match format {
                    Format::Blue => definition.to_xml(),
                    Format::Csound => definition.source(),
                };
                Ok(Prepared::Export(StagedExport::stage(path, &text)?))
            }
        }
    }
}

impl OpcodePanel {
    pub(super) fn drop_udo_files(
        &mut self,
        dragged: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.command_scope(window, cx) else {
            return;
        };
        if !self.accepts_transfer(&scope, window, cx) {
            self.report_refused_drop(&scope, window, cx);
            return;
        }
        file_drop::load(
            dragged,
            window,
            cx,
            dropped_definitions,
            move |panel, _, result, window, cx| {
                // Another selected row changes neither the list nor the anchor.
                let current = panel.command_scope(window, cx).is_some_and(|now| {
                    now.same_list(&scope) && panel.accepts_transfer(&now, window, cx)
                });
                if !current {
                    panel.report_refused_drop(&scope, window, cx);
                    return;
                }
                match result {
                    Ok(definitions) => {
                        let after = panel
                            .state()
                            .and_then(|state| scope.add_anchor(state))
                            .map(str::to_owned);
                        panel.request_command(
                            OpcodeCommand::Insert { after, definitions },
                            window,
                            cx,
                        );
                    }
                    Err(error) => alert(&error, window, cx),
                }
            },
        );
    }

    /// Say why the list takes nothing, while it still shows the same document.
    fn report_refused_drop(&self, from: &OpcodeSelection, window: &mut Window, cx: &mut App) {
        let Some(now) = self.command_scope(window, cx) else {
            return;
        };
        if !now.same_document(from) {
            return;
        }
        let pending =
            now.same_revision(from) && (self.dirty(cx) || !self.project.read(cx).can_set_range(cx));
        let message = if pending {
            file_drop::PENDING
        } else {
            file_drop::CHANGED
        };
        file_drop::refuse(message, window, cx);
    }

    pub(super) fn import_file(
        &self,
        csound: bool,
        from: OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let format = Format::from_csound(csound);
        let project_folder = self.project.read(cx).directory().map(Path::to_path_buf);
        self.transfer_file(
            from,
            FileAction::Import(format),
            window,
            cx,
            |window, cx| {
                let picker = crate::file_dialog::open_paths(
                    format
                        .picker_spec(true)
                        .request()
                        .project_folder(project_folder),
                    window,
                    cx,
                );
                async move {
                    let paths = picker.await.map_err(|error| error.to_string())?;
                    Ok(paths.and_then(|mut paths| (paths.len() == 1).then(|| paths.remove(0))))
                }
            },
        );
    }

    pub(super) fn export_file(
        &self,
        csound: bool,
        definition: OpcodeDefinition,
        from: OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let format = Format::from_csound(csound);
        let directory = self
            .project
            .read(cx)
            .directory()
            .map(Path::to_path_buf)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let name = format.suggested_name(&definition.name);
        self.transfer_file(
            from,
            FileAction::Export(format, definition),
            window,
            cx,
            |window, cx| {
                let picker = crate::file_dialog::save_path(
                    format
                        .picker_spec(false)
                        .request()
                        .starting_folder(Some(directory))
                        .suggested_name(Some(&name)),
                    window,
                    cx,
                );
                async move { picker.await.map_err(|error| error.to_string()) }
            },
        );
    }

    fn transfer_file<F>(
        &self,
        from: OpcodeSelection,
        action: FileAction,
        window: &mut Window,
        cx: &mut Context<Self>,
        pick: impl FnOnce(&mut Window, &mut App) -> F,
    ) where
        F: Future<Output = Result<Option<PathBuf>, String>> + 'static,
    {
        if !self.accepts_transfer(&from, window, cx) {
            return;
        }
        let Some(prompt) = self
            .project
            .update(cx, |project, cx| project.begin_prompt(cx))
        else {
            return;
        };
        let chooser = pick(window, cx);
        let project = self.project.downgrade();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |source, cx| {
            let choice = chooser.await;
            // Release the native-picker prompt even if its pane or frame closed.
            let current = project
                .update(cx, |project, cx| project.finish_prompt(prompt, cx))
                .unwrap_or(false);
            if !current {
                return;
            }
            let result = match choice {
                Ok(Some(path)) if with_current(&source, &from, cx, |_, _, _| ()).is_some() => {
                    executor.spawn(async move { action.prepare(path) }).await
                }
                Ok(_) => return,
                Err(error) => Err(format!("Cannot choose a UDO file: {error}")),
            };
            match result {
                Ok(Prepared::Import(definitions)) => {
                    let _ = with_current(&source, &from, cx, |panel, window, cx| {
                        panel.request_command(
                            OpcodeCommand::Insert {
                                after: None,
                                definitions,
                            },
                            window,
                            cx,
                        );
                    });
                }
                Ok(Prepared::Export(staged)) => {
                    let mut staged = Some(staged);
                    let _ = with_current(&source, &from, cx, |_, window, cx| {
                        // Rendering, writing and syncing are complete. Keep the
                        // final no-clobber publication in this update so a tab
                        // or owner transition cannot overtake the validation.
                        if let Some(file) = staged.take()
                            && let Err(error) = file.publish()
                        {
                            alert(&error, window, cx);
                        }
                    });
                    if let Some(stale) = staged {
                        executor.spawn(async move { drop(stale) }).await;
                    }
                }
                Err(error) => {
                    let _ = with_current(&source, &from, cx, |_, window, cx| {
                        alert(&error, window, cx);
                    });
                }
            }
        })
        .detach();
    }
}

fn with_current<R>(
    source: &WeakEntity<OpcodePanel>,
    from: &OpcodeSelection,
    cx: &mut AsyncApp,
    action: impl FnOnce(&mut OpcodePanel, &mut Window, &mut Context<OpcodePanel>) -> R,
) -> Option<R> {
    from.host
        .update(cx, |_, window, cx| {
            source.update(cx, |panel, cx| {
                panel
                    .accepts_transfer(from, window, cx)
                    .then(|| action(panel, window, cx))
            })
        })
        .ok()?
        .ok()
        .flatten()
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().is_some_and(|extension| {
        extensions
            .iter()
            .any(|expected| extension.eq_ignore_ascii_case(expected))
    })
}

fn read_text(path: &Path) -> io::Result<String> {
    let size = |metadata: &std::fs::Metadata| {
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a regular UDO file.",
            ));
        }
        if metadata.len() > MAX_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, TOO_LARGE));
        }
        Ok(())
    };
    size(&path.metadata()?)?;
    let file = File::open(path)?;
    size(&file.metadata()?)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, TOO_LARGE));
    }
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "The UDO file must be UTF-8 text.",
        )
    })
}

struct StagedExport {
    path: PathBuf,
    file: NamedTempFile,
}

impl StagedExport {
    fn stage(path: PathBuf, text: &str) -> Result<Self, String> {
        if text.len() as u64 > MAX_BYTES {
            return Err(TOO_LARGE.into());
        }
        let file = atomic_file::stage(&path, |file| file.write_all(text.as_bytes()))
            .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
        Ok(Self { path, file })
    }

    fn publish(self) -> Result<(), String> {
        self.file
            .persist_noclobber(&self.path)
            .map(drop)
            .map_err(|error| {
                if error.error.kind() == io::ErrorKind::AlreadyExists {
                    format!(
                        "{} already exists. Choose a new filename.",
                        self.path.display()
                    )
                } else {
                    format!("Cannot write {}: {}", self.path.display(), error.error)
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, MAX_BYTES, OpcodeDefinition, OpcodePanel, StagedExport};
    use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
    use std::fs;

    const XML: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/project-udos.blue"
    ));
    const CODE: &str = "aSignal xin\nxout aSignal\n";

    fn definition() -> OpcodeDefinition {
        OpcodeDefinition {
            name: "ImportedFromDisk".into(),
            style: blue_data::project::ProjectOpcodeStyle::Classic,
            out_types: "a".into(),
            inputs: "a".into(),
            code: CODE.into(),
            comments: "Multiline\ncomment <&> λ".into(),
        }
    }

    #[test]
    fn reads_both_formats_and_rejects_incomplete_csound_batches() {
        let dir = tempfile::tempdir().unwrap();
        let definition = definition();
        let blue = dir.path().join("Übertragung.BLUEUDO");
        fs::write(&blue, definition.to_xml()).unwrap();
        assert_eq!(Format::Blue.read(&blue).unwrap(), vec![definition.clone()]);
        let csound = dir.path().join("Übertragung.inc");
        let source = definition.source();
        fs::write(&csound, &source).unwrap();
        let imported = Format::Csound.read(&csound).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].name, definition.name);
        assert_eq!(imported[0].code.trim(), CODE.trim());
        assert!(imported[0].comments.is_empty());
        fs::write(&csound, format!("{source}opcode Incomplete, a, a\n")).unwrap();
        assert!(Format::Csound.read(&csound).is_err());
    }

    #[test]
    fn rejects_invalid_utf8_directories_and_oversized_files() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            Format::Blue
                .read(std::path::Path::new("relative.blueUDO"))
                .is_err()
        );
        let path = dir.path().join("large.udo");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert!(Format::Csound.read(&path).unwrap_err().contains("192 MiB"));
        drop(file);
        fs::write(&path, [0xff]).unwrap();
        assert!(Format::Csound.read(&path).unwrap_err().contains("UTF-8"));
        let folder = dir.path().join("directory.orc");
        fs::create_dir(&folder).unwrap();
        assert!(
            Format::Csound
                .read(&folder)
                .unwrap_err()
                .contains("regular")
        );
    }

    #[test]
    fn no_clobber_also_guards_added_extensions_and_removes_staging() {
        let dir = tempfile::tempdir().unwrap();
        let choice = dir.path().join("Gain.backup");
        let path = Format::Blue.export_path(choice).unwrap();
        assert_eq!(path.file_name().unwrap(), "Gain.backup.blueUDO");
        let export = StagedExport::stage(path.clone(), "export").unwrap();
        let temporary = export.file.path().to_path_buf();
        assert!(!path.exists());
        fs::write(&path, "created after staging").unwrap();
        assert!(export.publish().unwrap_err().contains("already exists"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "created after staging");
        assert!(!temporary.exists());
        let export = StagedExport::stage(path.clone(), "other export").unwrap();
        assert!(export.publish().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "created after staging");
    }

    fn workspace(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<OpcodePanel>, VisualTestContext) {
        let (dir, shell, mut view) = crate::test_support::open_score(cx, XML, true);
        view.dispatch_action(crate::ShowOpcodes);
        view.run_until_parked();
        let panel = cx.read(|cx| shell.read(cx).opcodes.as_ref().unwrap().clone());
        (dir, panel, view)
    }

    #[gpui::test]
    fn picker_cancel_and_stale_owner_cannot_apply_import(cx: &mut TestAppContext) {
        let (dir, panel, mut view) = workspace(cx);
        let path = dir.path().join("Imported.blueUDO");
        fs::write(&path, definition().to_xml()).unwrap();
        let start = cx.read(|cx| panel.read(cx).state().unwrap().revision);
        let import = |view: &mut VisualTestContext| {
            view.update(|window, cx| {
                panel.update(cx, |panel, cx| {
                    let from = panel.command_scope(window, cx).unwrap();
                    panel.import_file(false, from, window, cx);
                })
            });
            view.run_until_parked();
        };
        import(&mut view);
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| None);
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| panel.read(cx).state().unwrap().revision),
            start
        );

        import(&mut view);
        view.update(|_, cx| panel.update(cx, |panel, cx| panel.deactivate(cx)));
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| panel.read(cx).state().unwrap().revision),
            start
        );

        import(&mut view);
        cx.simulate_path_prompt_response(|_| Some(vec![path]));
        view.run_until_parked();
        cx.read(|cx| {
            let state = panel.read(cx).state().unwrap();
            assert_eq!(state.revision, start + 1);
            assert_eq!(
                OpcodeDefinition::from(state.opcodes.last().unwrap()),
                definition()
            );
        });
    }

    #[gpui::test]
    fn export_uses_captured_definition_and_stale_selection_creates_no_file(
        cx: &mut TestAppContext,
    ) {
        let (dir, panel, mut view) = workspace(cx);
        let expected = view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let row = panel.state().unwrap().opcodes[0].clone();
                assert!(panel.select(&row.id, window, cx));
                OpcodeDefinition::from(&row)
            })
        });
        view.run_until_parked();
        let export = |view: &mut VisualTestContext| {
            view.update(|window, cx| {
                panel.update(cx, |panel, cx| {
                    let from = panel.command_scope(window, cx).unwrap();
                    panel.export_file(true, expected.clone(), from, window, cx);
                })
            });
            view.run_until_parked();
        };
        let stale = dir.path().join("Stale.udo");
        export(&mut view);
        assert!(cx.did_prompt_for_new_path());
        view.update(|_, cx| panel.update(cx, |panel, cx| panel.deactivate(cx)));
        cx.simulate_new_path_selection(|_| Some(stale.clone()));
        view.run_until_parked();
        assert!(!stale.exists());

        let live = dir.path().join("New");
        export(&mut view);
        cx.simulate_new_path_selection(|_| Some(live.clone()));
        view.run_until_parked();
        assert_eq!(
            fs::read_to_string(live.with_extension("udo")).unwrap(),
            expected.source()
        );
    }
}
