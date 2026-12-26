//! Authorize local media after the opening window has finished recovery.
//! Never obtain a grant from a project path, an asset reference or a backup.
use super::{Playback, ProjectEditor, Workbench, files};
use crate::{Input, file_dialog};
use gpui_kit::*;
use std::path::{Path, PathBuf};

struct Request {
    file: PathBuf,
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

impl Request {
    fn capture(editor: &ProjectEditor) -> Option<Self> {
        editor.history()?;
        let patch = &editor.transport()?.patch;
        Some(Self {
            file: editor.path()?.to_owned(),
            document: patch.document.clone(),
            revision: patch.revision,
            prompt: editor.prompt_epoch(),
        })
    }

    fn current(
        &self,
        shell: &Workbench,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Option<Entity<ProjectEditor>> {
        let Playback::Project(editor) = &shell.playback else {
            return None;
        };
        let project = editor.read(cx);
        let patch = &project.transport()?.patch;
        (!shell.retired
            && Workbench::owns_window(window, cx)
            && project.path() == Some(self.file.as_path())
            && patch.document == self.document
            && patch.revision == self.revision
            && project.prompt_epoch() == self.prompt
            && !shell.frame_prompt_active(cx)
            && !window.has_active_prompt()
            && !project.script_prompt_open()
            && !shell.project_has_modal(window, cx))
        .then(|| editor.clone())
    }

    async fn pick(
        &self,
        owner: &WeakEntity<Workbench>,
        cx: &mut AsyncWindowContext,
    ) -> Result<Option<PathBuf>, String> {
        let picker = cx.update(|window, cx| {
            let shell = owner.upgrade()?;
            shell.update(cx, |shell, cx| {
                self.current(shell, window, cx)?;
                let request = file_dialog::specs::PROJECT_AUDIO_FOLDER
                    .request()
                    .starting_folder(self.file.parent().map(Path::to_owned));
                Some(file_dialog::open_paths(request, window, cx))
            })
        });
        let Ok(Some(picker)) = picker else {
            return Ok(None);
        };
        let Some(paths) = picker.await.map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        cx.background_executor()
            .spawn(async move { check_folder(paths) })
            .await
            .map(Some)
    }
}

pub(in crate::workbench) fn on_open(
    input: &Input,
    startup: Option<files::Startup>,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) {
    let (path, request) = match input {
        Input::Project(editor) => (editor.path(), Request::capture(editor)),
        _ => (None, None),
    };
    let owner = cx.weak_entity();
    let skip_sibling = startup.as_ref().is_some_and(|startup| startup.skip_sibling);
    crate::recovery::discover_then(
        path,
        skip_sibling,
        cx.entity_id(),
        window,
        cx,
        move |window, cx| {
            let _ = owner.update(cx, |shell, cx| {
                shell.audio_open_pending = false;
                let Some(request) = request else { return };
                if shell.picking {
                    return;
                }
                let Some(editor) = request.current(shell, window, cx) else {
                    return;
                };
                if editor.read(cx).track_audio_root().is_some() {
                    shell.discover_missing_audio(startup, window, cx);
                } else {
                    shell.ask_audio_folder(false, startup, window, cx);
                }
            });
        },
    );
}

fn check_folder(paths: Vec<PathBuf>) -> Result<PathBuf, String> {
    let [path] = paths.as_slice() else {
        return Err("Choose one audio folder.".into());
    };
    if !path.is_absolute() {
        return Err("Choose an absolute folder path.".into());
    }
    let root = path.canonicalize().map_err(|e| e.to_string())?;
    // Check directory access without walking or decoding its contents.
    std::fs::read_dir(&root).map_err(|e| e.to_string())?;
    Ok(root)
}

impl Workbench {
    pub(super) fn offer_audio_folder(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_audio_folder(manual, None, window, cx);
    }

    fn ask_audio_folder(
        &mut self,
        manual: bool,
        startup: Option<files::Startup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Playback::Project(editor) = &self.playback else {
            return;
        };
        let project = editor.read(cx);
        let Some(request) = Request::capture(project) else {
            return;
        };
        if self.picking
            || project.track_audio_root().is_some()
            || request.current(self, window, cx).is_none()
        {
            return;
        }
        if editor
            .read(cx)
            .history()
            .is_none_or(|history| history.document().repairable_audio_paths().is_empty())
        {
            if manual {
                files::alert("No unresolved audio files.", window, cx);
            }
            return;
        }
        self.picking = true;
        let question = window.prompt(
            PromptLevel::Info,
            "Allow this project to use local audio?",
            Some("Choose a folder for this session. Blue will look there for recordings, show waveforms and check for missing files. You can also choose later from Missing Audio Assets."),
            &["Cancel", "Choose Folder…"],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let folder = if matches!(question.await, Ok(1)) {
                request.pick(&owner, cx).await
            } else {
                Ok(None)
            };
            Self::finish_file_prompt(owner, cx, |shell, window, cx| {
                let Some(editor) = request.current(shell, window, cx) else { return };
                if editor.read(cx).track_audio_root().is_some() {
                    return;
                }
                match folder {
                    Ok(Some(root)) => {
                        editor.update(cx, |editor, cx| editor.grant_audio_folder(root, cx));
                        shell.scan_audio(manual, startup, window, cx);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let claim = crate::recovery::claim_project_question(editor.entity_id(), cx);
                        let answer = window.prompt(
                            PromptLevel::Warning,
                            "Blue project",
                            Some(&format!("Cannot open the audio folder. {e}\nTry again from Missing Audio Assets.")),
                            &["OK"],
                            cx,
                        );
                        window.spawn(cx, async move |_| {
                            let _hold = (claim, startup);
                            _ = answer.await;
                        }).detach();
                    }
                }
            });
        }).detach();
    }
}
