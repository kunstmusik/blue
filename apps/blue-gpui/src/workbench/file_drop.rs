//! Files dragged from the File Manager or the operating system. A release is
//! the only authority a drop has: it reads or copies the one file it names and
//! never grants execution. A `.blue` project opens in its own window from any
//! target, so it never replaces the current project.
use super::{Workbench, file_manager::FileDrag, files, frames::Frame};
use gpui_kit::*;
use std::{
    any::Any,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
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
    offers(dragged, &["blue"]).then(|| &dragged[0])
}

/// Accept file drops on an element. An element with its own `can_drop` must
/// also let files through: Kit consumes a drag that a predicate rejects.
pub(super) fn on_files<V: 'static, E: InteractiveElement>(
    element: E,
    cx: &Context<V>,
    drop: impl Fn(&mut V, Vec<PathBuf>, &mut Window, &mut Context<V>) + 'static,
) -> E {
    let drop = Rc::new(drop);
    let external = drop.clone();
    element
        .on_drop(cx.listener(move |view, drag: &FileDrag, window, cx| {
            receive(view, vec![drag.0.path.clone()], &*drop, window, cx);
        }))
        .on_drop(
            cx.listener(move |view, dropped: &ExternalPaths, window, cx| {
                receive(view, dropped.paths().to_vec(), &*external, window, cx);
            }),
        )
}

fn receive<V>(
    view: &mut V,
    dragged: Vec<PathBuf>,
    drop: &impl Fn(&mut V, Vec<PathBuf>, &mut Window, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) {
    if !open_if_project(&dragged, window, cx) {
        drop(view, dragged, window, cx);
    }
}

/// GPUI hit-tests nothing while the last input was a key, and the platform's
/// file drag events do not change that, so a drop after a shortcut would be
/// lost. One mouse move at the drag position restores targeting. A window root
/// applies this once.
pub(super) fn follow_external_drags<E: InteractiveElement>(element: E) -> E {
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

/// The window's Workbench, directly or through its detached frame. Deferred so
/// the panel that received the drop is no longer borrowed.
fn open_project(path: PathBuf, window: &mut Window, cx: &mut App) {
    window.defer(cx, move |window, cx| {
        let Some(root) = window.root::<gpui_kit::component::Root>().flatten() else {
            return;
        };
        let view = crate::window_content(root.read(cx), cx);
        let owner = view.clone().downcast::<Workbench>().ok().or_else(|| {
            let frame = view.downcast::<Frame>().ok()?;
            frame.read(cx).owner.upgrade()
        });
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
