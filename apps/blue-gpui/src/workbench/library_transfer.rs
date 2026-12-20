//! A workbench resource clipboard, separate from ordinary text paste. A
//! project row resolves its detached contents only when the drag starts.
use crate::style::{palette, unit};
use blue_host::libraries::LibraryType;
use gpui_kit::*;
use std::{any::Any, cell::OnceCell, rc::Rc};

type SourceGuard = dyn Fn(&App) -> bool;
type DragSource = dyn Fn(&Window, &App) -> Option<Transfer>;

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

struct Clipboard(Option<Transfer>, u64, bool);

/// Reserve the resource clipboard while the selected XML is read. A late
/// completion must never replace a newer copy or expose an older local paste.
pub(super) fn reserve(cx: &mut App) -> u64 {
    let next = generation(cx) + 1;
    cx.set_global(Clipboard(None, next, true));
    next
}
pub(super) fn generation(cx: &App) -> u64 {
    cx.try_global::<Clipboard>().map_or(0, |v| v.1)
}
impl Global for Clipboard {}

pub(super) fn current(cx: &App) -> Option<Transfer> {
    let value = cx.try_global::<Clipboard>()?.0.as_ref()?;
    value.valid(cx).then(|| value.clone())
}

/// A stale resource still occupies the clipboard. Destinations must not
/// fall back to an older local copy after its origin is invalidated.
pub(super) fn has_clipboard_value(cx: &App) -> bool {
    cx.try_global::<Clipboard>()
        .is_some_and(|clipboard| clipboard.0.is_some() || clipboard.2)
}

pub(super) fn allows_score_clipboard(document: &str, cx: &App) -> bool {
    if cx.try_global::<Clipboard>().is_some_and(|c| c.2) {
        return false;
    }
    cx.try_global::<Clipboard>()
        .and_then(|clipboard| clipboard.0.as_ref())
        .is_none_or(|value| value.score_document.as_deref() == Some(document))
}

pub(super) fn is_current(value: &Transfer, cx: &App) -> bool {
    current(cx).is_some_and(|latest| Rc::ptr_eq(&latest.identity, &value.identity))
}

pub(super) fn copy(value: Transfer, cx: &mut App) {
    if value.valid(cx) {
        cx.set_global(Clipboard(Some(value), generation(cx) + 1, false));
    }
}

pub(super) fn clear(cx: &mut App) {
    cx.set_global(Clipboard(None, generation(cx) + 1, false));
}

/// Kit fixes the type and value of a drag at render. Keep the captured
/// row as a resolver until its press crosses the native drag threshold.
pub(super) struct ProjectDrag {
    kind: LibraryType,
    name: String,
    source: Box<DragSource>,
    resolved: OnceCell<Option<Transfer>>,
}

impl ProjectDrag {
    pub fn new(
        kind: LibraryType,
        name: String,
        source: impl Fn(&Window, &App) -> Option<Transfer> + 'static,
    ) -> Self {
        Self {
            kind,
            name,
            source: Box::new(source),
            resolved: OnceCell::new(),
        }
    }

    pub fn start(
        &self,
        _: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<DragPreview> {
        self.resolved.get_or_init(|| {
            (self.source)(window, cx).filter(|value| value.kind == self.kind && value.valid(cx))
        });
        preview(&self.name, cx)
    }

    pub fn transfer(&self) -> Option<Transfer> {
        self.resolved.get()?.clone()
    }
}

pub(super) fn drag_value<'a>(data: &'a dyn Any, cx: &App) -> Option<&'a Transfer> {
    let transfer = data
        .downcast_ref::<Transfer>()
        .or_else(|| data.downcast_ref::<ProjectDrag>()?.resolved.get()?.as_ref())?;
    transfer.valid(cx).then_some(transfer)
}

fn preview(name: &str, cx: &mut App) -> Entity<DragPreview> {
    cx.new(|_| DragPreview(name.to_owned().into()))
}

pub(super) struct DragPreview(SharedString);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(unit(240.))
            .h(unit(26.))
            .flex()
            .items_center()
            .px(unit(8.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::FOCUS))
            .bg(rgb(palette::SIDEBAR))
            .text_color(rgb(palette::FOREGROUND))
            .text_size(unit(12.))
            .child(div().truncate().child(self.0.clone()))
    }
}
