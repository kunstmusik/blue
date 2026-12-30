//! A project belongs to its primary Workbench. Floating panels forward
//! commands there and never add a stop to the project cycle.
use super::{Input, Playback, ProjectEditor, Workbench, open_path};
mod destination;
use crate::{project::ProjectSession, recovery, welcome::Welcome};
pub(super) use destination::Replacement;
use destination::{Choice, Review, decide, install};
use gpui_kit::{component::WindowExt, *};
use std::{
    cell::Cell,
    collections::{HashSet, VecDeque},
    future::poll_fn,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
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
        "Open Project Warning",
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
    skip_sibling: bool,
    source: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> Task<()> {
    let path = editor
        .path()
        .map_or_else(String::new, |path| path.display().to_string());
    let opening = open_prepared(Input::from(editor), skip_sibling, cx);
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

#[derive(Clone, PartialEq)]
struct Owner {
    id: EntityId,
    window: AnyWindowHandle,
    editor: EntityId,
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
                editor: project.entity_id(),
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
    Existing(Owner, Review),
    Repeated,
    Backup,
    New(Box<ProjectSession>, Option<Review>, bool),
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
    let target = blue_host::conventional_path(&target);
    // Pin directory links too. Otherwise moving an alias after Open would
    // redirect both the owner's subsequent Save and duplicate detection.
    let mut same_parent = path.parent() == target.parent();
    if cfg!(target_os = "macos") && (path.starts_with("/tmp") || path.starts_with("/var")) {
        // Preserve macOS's conventional system aliases only if the entire
        // remaining path matches. A link below either prefix must be pinned.
        same_parent |= target.strip_prefix("/private").ok() == path.strip_prefix("/").ok();
    }
    if path.is_symlink() || !same_parent {
        super::project_path(target, false)
    } else {
        Ok(path)
    }
}

fn matching_owner<'a>(path: &Path, projects: &'a [Owner], source: EntityId) -> Option<&'a Owner> {
    projects
        .iter()
        .filter(|p| p.path.as_ref().is_some_and(|other| same_file(path, other)))
        .min_by_key(|p| (p.id != source, !p.editable))
}

// Match the launch policy. Explicit recovery is a separate request even
// when the original is newer. Reserve it in either order, including Welcome.
pub(crate) fn explicit_sibling(original: &Path, backups: &[PathBuf]) -> bool {
    let mut sibling = original.as_os_str().to_owned();
    sibling.push("~");
    let sibling = Path::new(&sibling);
    backups.iter().any(|backup| {
        backup == sibling
            || (backup.file_name() == sibling.file_name()
                && backup.parent().zip(sibling.parent()).is_some_and(|(a, b)| {
                    a.is_dir() && b.is_dir() && same_file::is_same_file(a, b).unwrap_or(false)
                }))
    })
}

fn resolve(
    selected: PathBuf,
    projects: &[Owner],
    source: EntityId,
    seen: &VecDeque<Arc<same_file::Handle>>,
    backups: &[PathBuf],
) -> Selection {
    // Check backups by their exact requested names. A rejected .blue~ link
    // is not a review of its target, which may have a different original.
    if recovery::is_backup(&selected) {
        return Selection::Backup;
    }
    let path = match project_target(selected.clone()) {
        Ok(path) => path,
        Err(error) => return Selection::Refused(error),
    };
    let review = Review::capture(selected, &path);
    if review
        .as_ref()
        .is_some_and(|file| seen.contains(&file.original))
    {
        return Selection::Repeated;
    }
    if path.is_file()
        && let Some(owner) = matching_owner(&path, projects, source)
    {
        return match review {
            Some(review) => Selection::Existing(owner.clone(), review),
            None => Selection::Refused(format!(
                "Could not confirm the identity of {}.",
                path.display()
            )),
        };
    }
    let skip_sibling = explicit_sibling(&path, backups);
    let session = ProjectSession::open(path, true, None, None);
    if let Some(review) = &review
        && !review.same_target()
    {
        return Selection::Refused("The selected file changed. Open it again.".to_owned());
    }
    Selection::New(Box::new(session), review, skip_sibling)
}

enum Step {
    Done,
    Retry,
    Stop,
    Question(Task<()>),
    Decision(Task<Option<EntityId>>),
}

/// Reserve the first valid Welcome path for the end. Replacing Welcome
/// earlier would invalidate later recovery questions. Resolve it again
/// after those answers in case another window opened or saved it meanwhile.
pub(crate) fn open_projects(paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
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
                run_batch(paths, welcome, source, cx).await;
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
    welcome: bool,
    mut source: EntityId,
    cx: &mut AsyncWindowContext,
) {
    let backups: Arc<[PathBuf]> = paths
        .iter()
        .filter(|p| p.is_absolute() && recovery::is_backup(p))
        .cloned()
        .collect();
    let mut names = HashSet::new();
    let mut paths = paths
        .into_iter()
        .filter(|p| names.insert(p.clone()))
        .collect::<Vec<_>>()
        .into_iter();
    let mut first: Option<PathBuf> = None;
    // Keep the checked identities, not aliases which may be redirected
    // while a prompt is up. Bound descriptor use on large batches. Older
    // entries still have the normal live-owner and exact-path checks.
    const MAX_IDENTITIES: usize = 64;
    let mut seen = VecDeque::new();
    let mut decided = false;
    loop {
        let reserved = paths.len() == 0;
        let Some(path) = paths.next().or_else(|| first.take()) else {
            return;
        };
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
        loop {
            let Ok(snapshot) = cx.update(|w, cx| owners(w, cx)) else {
                return;
            };
            let prior = if reserved {
                VecDeque::new()
            } else {
                seen.clone()
            };
            let file = path.clone();
            let explicit = backups.clone();
            let (snapshot, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = resolve(file, &snapshot, source, &prior, &explicit);
                    (snapshot, result)
                })
                .await;
            let outcome = cx.update(|window, cx| {
                if !available(source, window, cx) {
                    return Step::Stop;
                }
                // A competing Open, Close or Save As can change the answer.
                if owners(window, cx) != snapshot {
                    return Step::Retry;
                }
                let mut remember = |review: &Review| {
                    if seen.len() == MAX_IDENTITIES {
                        seen.pop_front();
                    }
                    seen.push_back(review.original.clone());
                };
                match result {
                    Selection::Refused(message) => {
                        return Step::Question(warning(source, &message, window, cx));
                    }
                    Selection::Repeated => return Step::Done,
                    Selection::Backup => {
                        return Step::Question(recovery::check_backup(
                            path.clone(),
                            None,
                            window,
                            cx,
                        ));
                    }
                    Selection::Existing(owner, review) => {
                        remember(&review);
                        return decide(source, review, Choice::Existing(owner), window, cx);
                    }
                    Selection::New(session, review, skip_sibling) => {
                        let editor = ProjectEditor::new(*session);
                        if editor.history().is_none() {
                            let message = format!(
                                "Could not open {}.\n\n{}",
                                path.display(),
                                editor.diagnostics().join("\n")
                            );
                            if skip_sibling {
                                return Step::Question(warning(source, &message, window, cx));
                            }
                            return Step::Question(recovery::check_backup(
                                path.clone(),
                                Some(message),
                                window,
                                cx,
                            ));
                        }
                        let Some(review) = review else {
                            return Step::Question(warning(
                                source,
                                "The selected file changed. Open it again.",
                                window,
                                cx,
                            ));
                        };
                        remember(&review);
                        if welcome && first.is_none() {
                            if paths.len() == 0 {
                                let signal = Rc::new(Signal::default());
                                install(
                                    editor,
                                    Startup {
                                        signal: signal.clone(),
                                        skip_sibling,
                                    },
                                    window,
                                    cx,
                                );
                                return Step::Question(window.spawn(cx, async move |_| {
                                    signal.until(std::future::pending()).await
                                }));
                            }
                            first = editor.path().map(Path::to_owned);
                        } else if !decided
                            && let Some(current) = snapshot.iter().find(|o| o.id == source)
                        {
                            decided = true;
                            return decide(
                                source,
                                review,
                                Choice::New {
                                    editor: Box::new(editor),
                                    current: current.clone(),
                                    more: paths.len() > 0,
                                    skip_sibling,
                                },
                                window,
                                cx,
                            );
                        } else {
                            return Step::Question(open_window(
                                editor,
                                skip_sibling,
                                source,
                                window,
                                cx,
                            ));
                        }
                    }
                }
                Step::Done
            });
            match outcome {
                Ok(Step::Retry) => continue,
                Ok(Step::Question(task)) => task.await,
                Ok(Step::Decision(task)) => {
                    let Some(next) = task.await else { return };
                    source = next;
                }
                Ok(Step::Done) => {}
                Ok(Step::Stop) | Err(_) => return,
            }
            break;
        }
    }
}
