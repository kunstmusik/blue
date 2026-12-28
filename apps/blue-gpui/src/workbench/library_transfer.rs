//! A workbench resource clipboard, separate from ordinary text paste. A
//! project row resolves its detached contents only when the drag starts.
use crate::style::{palette, unit};
use blue_data::project::ClipMode;
use blue_host::libraries::LibraryType;
use gpui_kit::*;
use std::{any::Any, cell::OnceCell, rc::Rc};

type SourceGuard = dyn Fn(&App) -> bool;
type DragResult = Result<Transfer, &'static str>;
type DragSource = dyn Fn(&Window, &App) -> DragResult;

#[derive(Clone)]
pub(super) struct Transfer {
    pub kind: LibraryType,
    pub name: String,
    pub xml: String,
    /// Present only for a shared definition whose link can be preserved
    /// within its originating project.
    pub project: Option<(String, String)>,
    /// Canonical definition text for verifying a shared link at the destination.
    pub project_definition_xml: Option<String>,
    /// A local Score clipboard contains the same copy with its authored geometry.
    pub score_document: Option<String>,
    identity: Rc<()>,
    project_paste: Option<String>,
    guard: Option<Rc<SourceGuard>>,
}

impl Transfer {
    pub fn detached(kind: LibraryType, name: String, xml: String) -> Self {
        Self {
            kind,
            name,
            xml,
            project: None,
            project_definition_xml: None,
            score_document: None,
            identity: Rc::new(()),
            project_paste: None,
            guard: None,
        }
    }

    /// Ordinary Copy may also feed a user library, while Paste into a
    /// project retains the originating project's clipboard boundary.
    pub fn restrict_project_paste(mut self, document: String) -> Self {
        self.project_paste = Some(document);
        self
    }

    pub fn can_paste_into(&self, document: &str) -> bool {
        self.project_paste
            .as_deref()
            .is_none_or(|owner| owner == document)
    }

    /// The owner supplies the current source revision check. A detached copy
    /// does not require the live project or item after it has been captured.
    pub fn guarded(mut self, guard: impl Fn(&App) -> bool + 'static) -> Self {
        self.guard = Some(Rc::new(guard));
        self
    }

    pub fn valid(&self, cx: &App) -> bool {
        self.guard.as_ref().is_none_or(|guard| guard(cx))
    }
}

/// The clip form of a copy. It alone keeps a launch mode and can hold an
/// audio clip.
#[derive(Clone)]
pub(super) struct ClipCopy {
    pub document: String,
    pub xml: Rc<str>,
    pub mode: ClipMode,
    /// The project's Score clipboard holds this same copy.
    pub score: bool,
}

impl ClipCopy {
    pub fn is_audio(&self) -> bool {
        self.xml.trim_start().starts_with("<audioClip")
    }
}

/// Every form of the latest copy, under one generation.
#[derive(Default)]
pub(super) struct Clipboard {
    value: Option<Transfer>,
    clip: Option<ClipCopy>,
    generation: u64,
    reserved: bool,
}

/// Reserve the resource clipboard while the selected XML is read. A late
/// completion must never replace a newer copy or expose an older local paste.
pub(super) fn reserve(cx: &mut App) -> u64 {
    let next = generation(cx) + 1;
    cx.set_global(Clipboard {
        generation: next,
        reserved: true,
        ..Default::default()
    });
    next
}
pub(super) fn generation(cx: &App) -> u64 {
    cx.try_global::<Clipboard>().map_or(0, |v| v.generation)
}
impl Global for Clipboard {}

pub(super) fn current(cx: &App) -> Option<Transfer> {
    let value = cx.try_global::<Clipboard>()?.value.as_ref()?;
    value.valid(cx).then(|| value.clone())
}

pub(super) fn clip(cx: &App) -> Option<ClipCopy> {
    cx.try_global::<Clipboard>()?.clip.clone()
}

/// A stale resource still occupies the clipboard. Destinations must not
/// fall back to an older local copy after its origin is invalidated.
pub(super) fn has_clipboard_value(cx: &App) -> bool {
    cx.try_global::<Clipboard>()
        .is_some_and(|c| c.value.is_some() || c.clip.is_some() || c.reserved)
}

pub(super) fn allows_score_clipboard(document: &str, cx: &App) -> bool {
    let Some(clipboard) = cx.try_global::<Clipboard>() else {
        return true;
    };
    if clipboard.reserved {
        return false;
    }
    if let Some(clip) = &clipboard.clip {
        return clip.score && clip.document == document;
    }
    clipboard
        .value
        .as_ref()
        .is_none_or(|value| value.score_document.as_deref() == Some(document))
}

pub(super) fn is_current(value: &Transfer, cx: &App) -> bool {
    current(cx).is_some_and(|latest| Rc::ptr_eq(&latest.identity, &value.identity))
}

pub(super) fn copy(value: Transfer, cx: &mut App) {
    if value.valid(cx) {
        set(Some(value), None, cx);
    }
}

/// Publish a clip with the resource form that Blue Live and libraries read,
/// when its content has one.
pub(super) fn copy_clip(clip: ClipCopy, value: Option<Transfer>, cx: &mut App) {
    set(value, Some(clip), cx);
}

pub(super) fn clear(cx: &mut App) {
    set(None, None, cx);
}

fn set(value: Option<Transfer>, clip: Option<ClipCopy>, cx: &mut App) {
    cx.set_global(Clipboard {
        value,
        clip,
        generation: generation(cx) + 1,
        reserved: false,
    });
}

#[derive(Clone, Copy)]
pub(super) enum DragOrigin {
    Project,
    UserLibrary,
}

/// Kit fixes the type and value of a drag at render. Keep the captured
/// row as a resolver until its press crosses the native drag threshold.
pub(super) struct ProjectDrag {
    pub origin: DragOrigin,
    pub mixer_row: Option<super::mixer::RowMove>,
    // Bind a Library drop to its first hovered Mixer presentation. A later
    // revision cannot turn a removed row into a drop on the list background.
    pub mixer_destination: OnceCell<super::mixer::Scope>,
    kind: LibraryType,
    name: String,
    source: Box<DragSource>,
    resolved: OnceCell<DragResult>,
    escape: OnceCell<Subscription>,
}

impl ProjectDrag {
    pub fn new(
        kind: LibraryType,
        name: String,
        source: impl Fn(&Window, &App) -> Option<Transfer> + 'static,
    ) -> Self {
        Self::with_origin(DragOrigin::Project, kind, name, move |window, cx| {
            source(window, cx).ok_or("Drag unavailable")
        })
    }

    pub fn from_library(
        kind: LibraryType,
        name: String,
        source: impl Fn(&Window, &App) -> DragResult + 'static,
    ) -> Self {
        Self::with_origin(DragOrigin::UserLibrary, kind, name, source)
    }

    fn with_origin(
        origin: DragOrigin,
        kind: LibraryType,
        name: String,
        source: impl Fn(&Window, &App) -> DragResult + 'static,
    ) -> Self {
        Self {
            kind,
            name,
            origin,
            mixer_row: None,
            mixer_destination: OnceCell::new(),
            source: Box::new(source),
            resolved: OnceCell::new(),
            escape: OnceCell::new(),
        }
    }

    pub fn start(
        &self,
        _: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<DragPreview> {
        // GPUI moves this payload into the active drag at the threshold.
        // Release or cancellation drops the interceptor with it, regardless
        // of tree focus or whether the source is in a detached frame.
        self.escape.get_or_init(|| {
            let host = window.window_handle();
            cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key == "escape"
                    && event.keystroke.modifiers == Modifiers::default()
                    && window.window_handle() == host
                    && cx.stop_active_drag(window)
                {
                    cx.stop_propagation();
                }
            })
        });
        let moving = self
            .mixer_row
            .as_ref()
            .is_some_and(|row| row.start(window, cx));
        let result = self.resolved.get_or_init(|| {
            if self.mixer_row.is_some() && !moving {
                return Err("Drag unavailable");
            }
            let value = (self.source)(window, cx)?;
            if value.kind != self.kind || !value.valid(cx) {
                return Err("Drag unavailable");
            }
            Ok(value)
        });
        // The gesture never acquires data after it starts, even if a
        // background read finishes before the mouse is released.
        preview(
            match result {
                Ok(_) => &self.name,
                Err(_) if moving => &self.name,
                Err(reason) => reason,
            },
            moving || self.kind == LibraryType::Effect,
            cx,
        )
    }

    #[cfg(test)]
    pub fn rejection(&self) -> Option<&'static str> {
        self.resolved.get()?.as_ref().err().copied()
    }

    pub fn transfer(&self) -> Option<Transfer> {
        self.resolved.get()?.clone().ok()
    }
}

pub(super) fn drag_value<'a>(data: &'a dyn Any, cx: &App) -> Option<&'a Transfer> {
    let transfer = data.downcast_ref::<Transfer>().or_else(|| {
        data.downcast_ref::<ProjectDrag>()?
            .resolved
            .get()?
            .as_ref()
            .ok()
    })?;
    transfer.valid(cx).then_some(transfer)
}

fn preview(name: &str, offset: bool, cx: &mut App) -> Entity<DragPreview> {
    cx.new(|_| DragPreview {
        label: name.to_owned().into(),
        offset,
    })
}

pub(super) struct DragPreview {
    label: SharedString,
    offset: bool,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chip = crate::style::drag_root(cx);
        // Keep the pointer and the insertion edge uncovered on short rows.
        let chip = if self.offset {
            chip.relative().top(-unit(36.))
        } else {
            chip
        };
        chip.debug_selector(|| "library-drag-chip".into())
            .max_w(unit(240.))
            .h(unit(26.))
            .flex()
            .items_center()
            .px(unit(8.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::FOCUS))
            .bg(rgb(palette::SIDEBAR))
            .child(
                div()
                    .truncate()
                    .child(crate::style::observed("drag-preview", self.label.clone())),
            )
    }
}
