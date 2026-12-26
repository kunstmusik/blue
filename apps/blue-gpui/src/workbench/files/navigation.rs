//! A project belongs to its primary Workbench. Floating panels forward
//! commands there and never add a stop to the project cycle.
use super::{Input, Playback, ProjectEditor, Workbench, open_path};
use crate::{project::ProjectSession, recovery, welcome::Welcome};
use gpui_kit::{component::WindowExt, *};
use std::{
    cell::Cell,
    future::poll_fn,
    path::{Path, PathBuf},
    rc::Rc,
    task::{Poll, Waker},
};

// Serialize interactive batches through window publication. A second batch
// resolves aliases against the published editor instead of racing its creation.
#[derive(Default)]
struct OpenQueue(Option<Task<()>>);
impl Global for OpenQueue {}

#[derive(Default)]
struct Signal {
    complete: Cell<bool>,
    waiter: Cell<Option<Waker>>,
}

impl Signal {
    fn release(&self) {
        self.complete.set(true);
        if let Some(waker) = self.waiter.take() {
            waker.wake();
        }
    }

    fn closed(self: &Rc<Self>, id: WindowId, cx: &App) -> Subscription {
        let signal = self.clone();
        cx.on_window_closed(move |_, closed| {
            if id == closed {
                signal.release();
            }
        })
    }

    async fn until(&self, mut task: impl Future<Output = ()> + Unpin) {
        poll_fn(|cx| {
            if self.complete.get() {
                return Poll::Ready(());
            }
            self.waiter.set(Some(cx.waker().clone()));
            std::pin::Pin::new(&mut task).poll(cx)
        })
        .await;
    }
}

/// Dropped on the final startup answer, cancellation or early return.
pub(in crate::workbench) struct Startup {
    signal: Rc<Signal>,
    pub(in crate::workbench) skip_sibling: bool,
}
impl Drop for Startup {
    fn drop(&mut self) {
        self.signal.release();
    }
}

fn warning(source: EntityId, message: &str, window: &mut Window, cx: &mut App) -> Task<()> {
    let Some(claim) = recovery::claim_question(Some(source), window, cx) else {
        return Task::ready(());
    };
    let answer = window.prompt(
        PromptLevel::Warning,
        "Blue project",
        Some(message),
        &["OK"],
        cx,
    );
    window.spawn(cx, async move |_| {
        let _claim = claim;
        _ = answer.await;
    })
}

/// The handle can already be closed if the user dismissed the window
/// during startup. A caller addressing it must still check its current root.
pub(crate) fn open_prepared(
    input: Input,
    skip_sibling: bool,
    cx: &mut App,
) -> Task<gpui_kit::Result<AnyWindowHandle>> {
    let signal = Rc::new(Signal::default());
    let startup = Startup {
        signal: signal.clone(),
        skip_sibling,
    };
    let opening = crate::open_app_window_task(cx, move |w, cx| {
        cx.new(|cx| Workbench::new_with_startup(input, Some(startup), w, cx))
    });
    cx.spawn(async move |cx| {
        let (handle, _) = opening.await?;
        let watch = cx.update(|cx| {
            cx.windows()
                .contains(&handle)
                .then(|| signal.closed(handle.window_id(), cx))
        });
        if let Some(_closed) = watch {
            signal.until(std::future::pending()).await;
        }
        Ok(handle)
    })
}

fn open_window(
    editor: ProjectEditor,
    source: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> Task<()> {
    let path = editor
        .path()
        .map_or_else(String::new, |path| path.display().to_string());
    let opening = open_prepared(Input::from(editor), false, cx);
    window.spawn(cx, async move |cx| {
        if let Err(error) = opening.await
            && let Ok(task) = cx.update(|w, cx| {
                warning(
                    source,
                    &format!("Could not open a window for {path}.\n{error}"),
                    w,
                    cx,
                )
            })
        {
            task.await;
        }
    })
}

#[derive(PartialEq)]
struct Owner {
    id: EntityId,
    window: AnyWindowHandle,
    path: Option<PathBuf>,
    editable: bool,
}

fn owners(window: &Window, cx: &App) -> Vec<Owner> {
    let mut projects = Vec::new();
    for handle in cx.windows() {
        let root = if handle == window.window_handle() {
            window
                .root::<component::Root>()
                .flatten()
                .map(|root| root.read(cx))
        } else {
            handle
                .downcast::<component::Root>()
                .and_then(|h| h.read(cx).ok())
        };
        let Some(root) = root else { continue };
        let Ok(shell) = crate::window_content(root, cx).downcast::<Workbench>() else {
            continue;
        };
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            continue;
        };
        let editor = project.read(cx);
        if !owner.retired && editor.document().is_some() {
            projects.push(Owner {
                id: shell.entity_id(),
                window: handle,
                path: editor.path().map(Path::to_owned),
                editable: editor.history().is_some(),
            });
        }
    }
    projects.sort_by_key(|owner| owner.id.as_u64());
    projects
}

fn activate(target: AnyWindowHandle, window: &mut Window, cx: &mut App) {
    if target == window.window_handle() {
        window.activate_window();
    } else {
        _ = target.update(cx, |_, window, _| window.activate_window());
    }
}

fn available(source: EntityId, window: &mut Window, cx: &mut App) -> bool {
    crate::window_content_id(window, cx) == Some(source)
        && !window.has_active_prompt()
        && !window.has_active_dialog(cx)
        && Workbench::recovery_prompt_key(window, cx)
            .is_some_and(|key| !recovery::question_pending(key, cx))
        && super::super::file_drop::window_owner(window, cx)
            .is_none_or(|owner| owner.update(cx, |owner, cx| !owner.project_has_modal(window, cx)))
}

impl Workbench {
    pub(in crate::workbench) fn cycle_project(
        &self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = cx.entity_id();
        window.defer(cx, move |window, cx| {
            if !available(source, window, cx) {
                return;
            }
            let projects = owners(window, cx);
            let Some(index) = projects.iter().position(|p| p.id == source) else {
                return;
            };
            let count = projects.len();
            if count > 1 {
                let offset = if next { 1 } else { count - 1 };
                activate(projects[(index + offset) % count].window, window, cx);
            }
        });
    }
}

enum Selection {
    Refused(String),
    Existing(EntityId),
    Pending,
    New(Box<ProjectSession>),
}

fn same_file(path: &Path, candidate: &Path) -> bool {
    // Do not open a FIFO or a device just to compare two names.
    candidate.is_file()
        && (path == candidate || same_file::is_same_file(path, candidate).unwrap_or(false))
}

/// Preserve missing paths for recovery. Bind symlinks to their regular
/// project target before lookup, loading, sidecar discovery or grants.
pub(crate) fn project_target(path: PathBuf) -> Result<PathBuf, String> {
    let target = match path.canonicalize() {
        Ok(target) => target,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => {
            return Ok(path);
        }
        Err(error) => return Err(format!("Cannot resolve {}.\n{error}", path.display())),
    };
    if recovery::is_backup(&target) {
        return Err(format!(
            "{} points to a recovery copy. Open the .blue~ recovery copy directly without grants: {}",
            path.display(),
            target.display()
        ));
    }
    if !target.is_file() {
        return Err(format!(
            "Expected a regular project file.\n{}",
            path.display()
        ));
    }
    if path.is_symlink() {
        super::project_path(blue_host::conventional_path(&target), false)
    } else {
        Ok(path)
    }
}

fn resolve(path: PathBuf, projects: &[Owner], pending: Option<PathBuf>, copy: bool) -> Selection {
    let path = match project_target(path) {
        Ok(path) => path,
        Err(error) => return Selection::Refused(error),
    };
    if !copy && path.is_file() {
        if pending.is_some_and(|p| same_file(&path, &p)) {
            return Selection::Pending;
        }
        if let Some(owner) = projects
            .iter()
            .filter(|p| {
                p.path
                    .as_ref()
                    .is_some_and(|candidate| same_file(&path, candidate))
            })
            .min_by_key(|p| !p.editable)
        {
            return Selection::Existing(owner.id);
        }
    }
    Selection::New(Box::new(ProjectSession::open(path, true, None, None)))
}

enum Step {
    Done,
    Retry,
    Stop,
    Question(Task<()>),
}

/// Reserve the first valid Welcome path for the end. Replacing Welcome
/// earlier would invalidate later recovery questions. Resolve it again
/// after those answers in case another window opened or saved it meanwhile.
pub(crate) fn open_projects(paths: Vec<PathBuf>, copy: bool, window: &mut Window, cx: &mut App) {
    let Some(source) = crate::window_content_id(window, cx) else {
        return;
    };
    let welcome = window
        .root::<component::Root>()
        .flatten()
        .is_some_and(|root| {
            crate::window_content(root.read(cx), cx)
                .downcast::<Welcome>()
                .is_ok()
        });
    let previous = cx.default_global::<OpenQueue>().0.take();
    let closed = Rc::new(Signal::default());
    let watch = closed.closed(window.window_handle().window_id(), cx);
    let handle = window.window_handle();
    let queued = cx.spawn(async move |cx| {
        if let Some(task) = previous {
            task.await;
        }
        let _watch = watch;
        let Ok(batch) = handle.update(cx, move |_, window, cx| {
            window.spawn(cx, async move |cx| {
                run_batch(paths, copy, welcome, source, cx).await;
            })
        }) else {
            return;
        };
        closed.until(batch).await;
    });
    cx.default_global::<OpenQueue>().0 = Some(queued);
}

async fn run_batch(
    paths: Vec<PathBuf>,
    copy: bool,
    welcome: bool,
    source: EntityId,
    cx: &mut AsyncWindowContext,
) {
    let mut paths = paths.into_iter();
    let mut first: Option<PathBuf> = None;
    while let Some(path) = paths.next().or_else(|| first.take()) {
        let Ok(true) = cx.update(|w, cx| available(source, w, cx)) else {
            return;
        };
        if let Err(error) = open_path(path.clone()) {
            let Ok(task) =
                cx.update(|w, cx| warning(source, &format!("{}\n{error}", path.display()), w, cx))
            else {
                return;
            };
            task.await;
            continue;
        }
        if recovery::is_backup(&path) {
            let Ok(task) = cx.update(|w, cx| recovery::check_backup(path, None, w, cx)) else {
                return;
            };
            task.await;
            continue;
        }
        loop {
            let Ok(snapshot) = cx.update(|w, cx| owners(w, cx)) else {
                return;
            };
            let pending = first.clone();
            let file = path.clone();
            let (snapshot, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = resolve(file, &snapshot, pending, copy);
                    (snapshot, result)
                })
                .await;
            let outcome = cx.update(|window, cx| {
                if !available(source, window, cx) {
                    return Step::Stop;
                }
                // A competing Open, Close or Save As can change the answer.
                if !copy && owners(window, cx) != snapshot {
                    return Step::Retry;
                }
                match result {
                    Selection::Refused(message) => {
                        return Step::Question(warning(source, &message, window, cx));
                    }
                    Selection::Pending => {}
                    Selection::Existing(id) => {
                        if let Some(owner) = snapshot.iter().find(|p| p.id == id) {
                            activate(owner.window, window, cx);
                            if owner.editable
                                && let Some(file) = &owner.path
                            {
                                crate::recents::record(file, cx);
                            }
                        }
                    }
                    Selection::New(session) => {
                        let editor = ProjectEditor::new(*session);
                        if editor.history().is_none() {
                            let message = format!(
                                "Could not open {}.\n\n{}",
                                path.display(),
                                editor.diagnostics().join("\n")
                            );
                            return Step::Question(recovery::check_backup(
                                path.clone(),
                                Some(message),
                                window,
                                cx,
                            ));
                        }
                        if welcome && first.is_none() {
                            if paths.len() == 0 {
                                let signal = Rc::new(Signal::default());
                                let startup = Startup {
                                    signal: signal.clone(),
                                    skip_sibling: false,
                                };
                                let view = cx.new(|cx| {
                                    Workbench::new_with_startup(
                                        Input::from(editor),
                                        Some(startup),
                                        window,
                                        cx,
                                    )
                                });
                                crate::replace_document_content(view.into(), window, cx);
                                return Step::Question(window.spawn(cx, async move |_| {
                                    signal.until(std::future::pending()).await
                                }));
                            } else {
                                first = editor.path().map(Path::to_owned);
                            }
                        } else {
                            return Step::Question(open_window(editor, source, window, cx));
                        }
                    }
                }
                Step::Done
            });
            match outcome {
                Ok(Step::Retry) => continue,
                Ok(Step::Question(task)) => task.await,
                Ok(Step::Done) => {}
                Ok(Step::Stop) | Err(_) => return,
            }
            break;
        }
    }
}
