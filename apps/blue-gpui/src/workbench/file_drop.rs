//! Files dragged from the File Manager or the operating system. A release is
//! the only authority a drop has: it reads or copies the one file it names and
//! never grants execution. A project or recovery copy opens in its own window from any
//! target, so it never replaces the current project.
use super::{Workbench, file_manager::FileDrag, files, frames::Frame};
use gpui_kit::*;
use std::{
    any::Any,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
pub(in crate::workbench) mod tests;

/// Shown when a drop's target changed while the window and document did not.
pub(super) const SCORE_CHANGED: &str = "The score changed while dragging. Drop again to retry.";
pub(super) const CHANGED: &str = "The project changed while dragging. Drop again to retry.";
/// Shown when a draft, picker or prompt, not a change, blocks a drop.
pub(super) const PENDING: &str = "Finish the pending edit first.";

// The external resource budget of the instrument, UDO and preset pickers.
const MAX_BYTES: u64 = 192 * 1024 * 1024;

/// Explain a refused drop. An open question already explains it, and on Linux
/// a second prompt would replace that question.
pub(super) fn refuse(message: &str, window: &mut Window, cx: &mut App) {
    if !window.has_active_prompt() {
        files::alert(message, window, cx);
    }
}

pub(super) fn paths(data: &dyn Any) -> Option<Vec<PathBuf>> {
    if let Some(drag) = data.downcast_ref::<FileDrag>() {
        return Some(vec![drag.0.path.clone()]);
    }
    data.downcast_ref::<ExternalPaths>()
        .map(|dropped| dropped.paths().to_vec())
}

pub(super) fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().is_some_and(|extension| {
        extensions
            .iter()
            .any(|expected| extension.eq_ignore_ascii_case(expected))
    })
}

/// Hover feedback asks about a single file without touching the filesystem.
pub(super) fn offers(dragged: &[PathBuf], extensions: &[&str]) -> bool {
    matches!(dragged, [path] if has_extension(path, extensions))
}

fn project(dragged: &[PathBuf]) -> Option<&PathBuf> {
    offers(dragged, crate::file_dialog::PROJECT_OPEN_EXTENSIONS).then(|| &dragged[0])
}

/// Accept file drops on an element. An element with its own `can_drop` must
/// also let files through: Kit consumes a drag that a predicate rejects.
pub(super) fn on_files<V: 'static, E: InteractiveElement>(
    element: E,
    cx: &Context<V>,
    drop: impl Fn(&mut V, Vec<PathBuf>, &mut Window, &mut Context<V>) + 'static,
) -> E {
    on_files_at(
        element,
        cx,
        |_, _, _, _| ((), None),
        move |view, dragged, _, window, cx| drop(view, dragged, window, cx),
    )
}

/// Resolve geometry and reserve any recording import at release. A later
/// release can supersede it before the File Manager worker even replies.
pub(super) type DropTarget<T> = (T, Option<Arc<AtomicBool>>);

pub(super) fn on_files_at<V: 'static, E: InteractiveElement, T: 'static>(
    element: E,
    cx: &Context<V>,
    capture: impl Fn(&mut V, &[PathBuf], &Window, &App) -> DropTarget<T> + Clone + 'static,
    drop: impl Fn(&mut V, Vec<PathBuf>, DropTarget<T>, &mut Window, &mut Context<V>) + 'static,
) -> E {
    let drop = Rc::new(drop);
    let external = drop.clone();
    let listed_target = capture.clone();
    element
        .on_drop(cx.listener(move |view, drag: &FileDrag, window, cx| {
            let target = listed_target(view, std::slice::from_ref(&drag.0.path), window, cx);
            let drop = drop.clone();
            receive_listed(
                view,
                drag,
                target.1.clone(),
                window,
                cx,
                move |view, path, window, cx| {
                    drop(view, vec![path], target, window, cx);
                },
            );
        }))
        .on_drop(
            cx.listener(move |view, dropped: &ExternalPaths, window, cx| {
                if !open_if_project(dropped.paths(), window, cx) {
                    let target = capture(view, dropped.paths(), window, cx);
                    external(view, dropped.paths().to_vec(), target, window, cx);
                }
            }),
        )
}

/// A root listener already holds its Workbench or Frame mutably. Panel
/// listeners can instead look the owner up through the window.
fn drop_project(
    view: &dyn Any,
    window: &Window,
    cx: &App,
) -> Option<Entity<crate::project::ProjectEditor>> {
    let project = |owner: &Workbench| match &owner.playback {
        super::Playback::Project(project) => Some(project.clone()),
        _ => None,
    };
    if let Some(owner) = view.downcast_ref::<Workbench>() {
        return project(owner);
    }
    if let Some(frame) = view.downcast_ref::<Frame>() {
        return project(frame.owner.upgrade()?.read(cx));
    }
    project(window_owner(window, cx)?.read(cx))
}

pub(super) fn receive_listed<V: 'static>(
    view: &V,
    drag: &FileDrag,
    cancelled: Option<Arc<AtomicBool>>,
    window: &mut Window,
    cx: &mut Context<V>,
    drop: impl FnOnce(&mut V, PathBuf, &mut Window, &mut Context<V>) + 'static,
) {
    let root = crate::window_content_id(window, cx);
    let revision = |view: &V, window: &Window, cx: &App| {
        let project = drop_project(view, window, cx)?;
        let patch = &project.read(cx).transport()?.patch;
        Some((patch.document.clone(), patch.revision))
    };
    let expected = revision(view, window, cx);
    let entry = drag.0.clone();
    let is_project = has_extension(&entry.path, crate::file_dialog::PROJECT_OPEN_EXTENSIONS);
    let checked = cx.background_spawn(async move {
        // A listed recovery copy must never become an ordinary project after
        // canonicalization, even when its link still has the listed target.
        let backup = crate::recovery::is_backup(&entry.path);
        if backup && !entry.path.symlink_metadata()?.is_file() {
            return Err(std::io::Error::other(
                "Choose a regular recovery copy, not a link.",
            ));
        }
        let path = entry.revalidate()?;
        if backup && !crate::recovery::is_backup(&path) {
            return Err(std::io::Error::other(
                "The recovery copy changed. Refresh the folder.",
            ));
        }
        Ok(path)
    });
    cx.spawn_in(window, async move |view, cx| {
        let result = checked.await;
        let _ = view.update_in(cx, |view, window, cx| {
            if cancelled.is_some_and(|token| token.load(Ordering::Acquire))
                || crate::window_content_id(window, cx) != root
            {
                return;
            }
            if revision(view, window, cx) != expected {
                return refuse(CHANGED, window, cx);
            }
            // Never follow the displayed symlink again after validation.
            match result {
                Err(error) => refuse(&format!("Cannot use the listed file: {error}"), window, cx),
                Ok(path) if is_project => open_project(path, window, cx),
                Ok(path) => drop(view, path, window, cx),
            }
        });
    })
    .detach();
}

/// GPUI hit-tests nothing while the last input was a key, and the platform's
/// file drag events do not change that, so a drop after a shortcut would be
/// lost. One mouse move at the drag position restores targeting. A window root
/// applies this once.
pub(crate) fn follow_external_drags<E: InteractiveElement>(element: E) -> E {
    element.on_drag_move(|_: &DragMoveEvent<ExternalPaths>, window, cx| {
        if window.last_input_was_keyboard() {
            window.defer(cx, |window, cx| {
                let moved = MouseMoveEvent {
                    position: window.mouse_position(),
                    pressed_button: Some(MouseButton::Left),
                    modifiers: window.modifiers(),
                };
                window.dispatch_event(InputEvent::to_platform_input(moved), cx);
            });
        }
    })
}

/// Returns whether the drop was one project file, which then opens.
pub(super) fn open_if_project(dragged: &[PathBuf], window: &mut Window, cx: &mut App) -> bool {
    let Some(path) = project(dragged) else {
        return false;
    };
    open_project(path.clone(), window, cx);
    true
}

pub(super) fn window_owner(window: &Window, cx: &App) -> Option<Entity<Workbench>> {
    let root = window.root::<gpui_kit::component::Root>().flatten()?;
    let view = crate::window_content(root.read(cx), cx);
    view.clone().downcast::<Workbench>().ok().or_else(|| {
        let frame = view.downcast::<Frame>().ok()?;
        frame.read(cx).owner.upgrade()
    })
}

/// Deferred so the panel that received the drop is no longer borrowed.
fn open_project(path: PathBuf, window: &mut Window, cx: &mut App) {
    let root = crate::window_content_id(window, cx);
    window.defer(cx, move |window, cx| {
        if crate::window_content_id(window, cx) != root {
            return;
        }
        let owner = window_owner(window, cx);
        if let Some(owner) = owner {
            owner.update(cx, |owner, cx| {
                owner.open_dropped_project(path, window, cx);
            });
        }
    });
}

/// The one file a list accepts, or a message that says why nothing happened.
pub(super) fn one_file(
    dragged: Vec<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> Option<PathBuf> {
    let [path] = <[PathBuf; 1]>::try_from(dragged)
        .map_err(|_| files::alert("Drop one file at a time.", window, cx))
        .ok()?;
    if path.is_dir() {
        files::alert("Drop a file, not a folder.", window, cx);
        return None;
    }
    Some(path)
}

/// Bounded text of a regular file with one of the list's extensions. The
/// caller's parser decides whether the content belongs.
pub(super) fn read_text(path: &Path, extensions: &[&str]) -> Result<String, String> {
    if !has_extension(path, extensions) {
        return Err(format!("Drop a .{} file.", extensions.join(" or .")));
    }
    let unreadable = |error: std::io::Error| format!("Cannot read {}: {error}", path.display());
    // Checked before opening: opening a pipe waits for its writer.
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("Expected a regular file of at most 192 MiB.".into());
    }
    let file = File::open(path).map_err(unreadable)?;
    let mut text = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(unreadable)?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Expected a regular file of at most 192 MiB.".into());
    }
    Ok(text)
}

pub(super) fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Read a dropped file on a worker. `then` must check that its target is still
/// the one the pointer was released on.
pub(super) fn load<V: 'static, T: Send + 'static>(
    dragged: Vec<PathBuf>,
    window: &mut Window,
    cx: &mut Context<V>,
    read: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
    then: impl FnOnce(&mut V, String, Result<T, String>, &mut Window, &mut Context<V>) + 'static,
) {
    let Some(path) = one_file(dragged, window, cx) else {
        return;
    };
    let name = name(&path);
    let worker = cx.background_executor().clone();
    cx.spawn_in(window, async move |view, cx| {
        let result = worker.spawn(async move { read(&path) }).await;
        let _ = view.update_in(cx, |view, window, cx| then(view, name, result, window, cx));
    })
    .detach();
}
