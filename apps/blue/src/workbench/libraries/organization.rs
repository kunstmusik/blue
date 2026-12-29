//! User-store organization only. Workbench authorizes writes against open
//! library drafts; repository operations own transactional validation.
mod form;
mod mutation;
use std::rc::Rc;

use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
pub(in crate::workbench) use mutation::{Mutation, MutationRequest, MutationResult};

use super::{Libraries, Preview, Row};
use crate::style::{palette, unit};
use crate::workbench::library_transfer::{self as transfers, ProjectDrag, Transfer};
use blue_host::libraries::{Error, Node, NodeKind};
use gpui_kit::{
    component::{
        Sizable, Size, WindowExt as _,
        input::Input,
        menu::{ContextMenuExt, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

impl EventEmitter<MutationRequest> for Libraries {}

#[derive(Default)]
pub(super) struct Organization {
    ticket: u64,
    pending: Option<Pending>,
    rename: Option<form::Name>,
    dialog: Option<form::Prompt>,
    cut: Option<Node>,
    cut_generation: u64,
    prefetch: Option<Rc<str>>,
    drag_scope: Rc<()>,
    pub(super) copying: Option<u64>,
    cached: Option<(String, u64, Transfer)>,
    issue: Option<String>,
}

pub(super) enum TransferRead {
    Hover(Rc<str>),
    Copy(u64),
}

impl Organization {
    pub(super) fn retire_query(&mut self) {
        // An inline field belongs to the departing row generation. A
        // submitted mutation still owns its reply until storage settles it.
        self.rename = None;
        self.invalidate_transfer();
    }

    pub(super) fn has_transfers(&self) -> bool {
        self.prefetch.is_some()
            || self.cached.is_some()
            || self.copying.is_some()
            || Rc::weak_count(&self.drag_scope) > 0
    }

    pub(super) fn retire_transfers(&mut self) {
        self.invalidate_transfer();
        self.copying = None;
    }

    // A query change retires a drag, but an explicit Copy of a saved row
    // survives browsing elsewhere in the same visible store.
    pub(super) fn invalidate_transfer(&mut self) {
        self.drag_scope = Rc::new(());
        self.cached = None;
        self.prefetch = None;
    }
    pub(super) fn preview(&mut self, preview: &Preview) {
        if self
            .prefetch
            .as_deref()
            .is_some_and(|id| id != preview.node.id)
        {
            return;
        }
        self.cached = Self::transfer(preview)
            .map(|value| (preview.node.id.clone(), preview.node.revision, value));
    }
    fn transfer(preview: &Preview) -> Option<Transfer> {
        let node = &preview.node;
        let dependencies = &preview.payload.dependencies;
        let unresolved = dependencies
            .get("unresolvedExternal")
            .or_else(|| dependencies.get("unresolved"))
            .is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|items| !items.is_empty()));
        (preview.payload.support_status == blue_host::libraries::SupportStatus::Supported
            && !preview.payload.payload_xml.is_empty()
            && !unresolved)
            .then(|| {
                Transfer::detached(
                    node.library_type,
                    node.display_name.clone(),
                    preview.payload.payload_xml.clone(),
                )
            })
    }
    pub(super) fn cached(&self, node: &Node) -> Option<&Transfer> {
        let (id, revision, value) = self.cached.as_ref()?;
        (*id == node.id && *revision == node.revision).then_some(value)
    }
}
#[derive(Clone)]
struct Target {
    node: Node,
    host: AnyWindowHandle,
    generation: u64,
    store_revision: u64,
}

impl Target {
    fn current(&self, libraries: &Libraries, window: &Window) -> bool {
        self.host == window.window_handle()
            && self.host == libraries.search.host
            && self.generation == libraries.generation
            && Some(self.store_revision) == libraries.revision
            && libraries.failure.is_none()
            && libraries
                .known_node(&self.node.id)
                .is_some_and(|node| node.revision == self.node.revision)
    }
}

struct Pending {
    ticket: u64,
    target: Target,
    command: Mutation,
}

#[derive(Clone, Copy)]
enum Action {
    CreateFolder,
    Rename,
    Duplicate,
    Copy,
    Cut,
    Paste,
    MoveUp,
    MoveDown,
    Delete,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::CreateFolder => "Create Folder…",
            Self::Rename => "Rename",
            Self::Duplicate => "Duplicate",
            Self::Copy => "Copy",
            Self::Cut => "Cut",
            Self::Paste => "Paste",
            Self::MoveUp => "Move Up",
            Self::MoveDown => "Move Down",
            Self::Delete => "Delete…",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::CreateFolder => "create-folder",
            Self::Rename => "rename",
            Self::Duplicate => "duplicate",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Paste => "paste",
            Self::MoveUp => "move-up",
            Self::MoveDown => "move-down",
            Self::Delete => "delete",
        }
    }
}

impl Libraries {
    pub(super) fn organization_busy(&self) -> bool {
        self.organization.pending.is_some()
            || self.organization.rename.is_some()
            || self.organization.dialog.is_some()
    }
    pub(super) fn current_library(&self) -> Option<blue_host::libraries::LibraryType> {
        self.filter.or_else(|| {
            let index = self.selected_index()?;
            match &self.rows[index] {
                Row::Node { node, .. } => Some(node.library_type),
                _ => None,
            }
        })
    }
    fn draft_pending(&self, id: &str, cx: &App) -> bool {
        self.item
            .as_ref()
            .and_then(|v| v.upgrade())
            .is_some_and(|i| i.read(cx).holds(id, cx))
    }
    fn drag_source(
        &self,
        target: &Target,
        window: &Window,
        cx: &App,
    ) -> Result<Transfer, &'static str> {
        if !target.current(self, window)
            || self.exchange_pending()
            || self.organization.pending.is_some()
        {
            return Err("Library changed. Retry drag.");
        }
        let id = target.node.id.clone();
        if self.draft_pending(&id, cx) {
            return Err("Save or revert before dragging.");
        }
        let Some(value) = self.organization.cached(&target.node) else {
            return Err(
                if self.organization.prefetch.as_deref() == Some(id.as_str()) {
                    "Loading. Retry drag or use Copy."
                } else {
                    "Drag unavailable. Try Copy."
                },
            );
        };
        // The destination may be this pane, already borrowed for update.
        // Check a weak lifetime and the draft owner without reading it again.
        let scope = Rc::downgrade(&self.organization.drag_scope);
        let editor = self.item.clone();
        Ok(value.clone().guarded(move |cx| {
            scope.upgrade().is_some()
                && editor.as_ref().is_none_or(|weak| {
                    weak.upgrade()
                        .is_some_and(|item| !item.read(cx).holds(&id, cx))
                })
        }))
    }

    pub(super) fn item_drag(&self, node: &Node, source: WeakEntity<Self>) -> ProjectDrag {
        let origin = self.organization_target_for_host(&node.id);
        ProjectDrag::from_library(
            node.library_type,
            node.display_name.clone(),
            move |window, cx| {
                let panel = source.upgrade().ok_or("Library closed")?;
                let target = origin.as_ref().ok_or("Drag unavailable. Try Copy.")?;
                panel.read(cx).drag_source(target, window, cx)
            },
        )
    }

    pub(super) fn hover_item(&mut self, node: &Node, cx: &mut Context<Self>) {
        if self.worker.is_none() || self.organization.prefetch.as_deref() == Some(node.id.as_str())
        {
            return;
        }
        // Supersede the last request even when this row is already warm.
        self.organization.prefetch = None;
        if self.organization.cached(node).is_none() {
            let ticket = Rc::<str>::from(node.id.as_str());
            self.organization.prefetch = Some(ticket.clone());
            self.fetch_transfer(node, TransferRead::Hover(ticket), cx);
        }
    }

    pub(super) fn organization_row(
        &self,
        row: Stateful<Div>,
        node: &Node,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let id = node.id.clone();
        let clicked = id.clone();
        let node_is_item = node.node_kind == NodeKind::Item;
        let destination = self.organization_target_for_host(&id);
        let kind = node.library_type;
        let apply = move |this: &mut Self,
                          value: &Transfer,
                          window: &mut Window,
                          cx: &mut Context<Self>| {
            if let Some(target) = destination.clone() {
                this.insert_transfer(target, value, window, cx);
            }
        };
        let dropped = apply.clone();
        let hover = node_is_item.then(|| node.clone());
        row.on_hover(cx.listener(move |panel, hovering: &bool, _, cx| {
            if *hovering && let Some(node) = &hover {
                panel.hover_item(node, cx);
            }
        }))
        .when(node_is_item, |row| {
            row.on_drag(self.item_drag(node, owner.clone()), ProjectDrag::start)
        })
        .can_drop(move |data, _, cx| {
            transfers::drag_value(data, cx).is_some_and(|v| v.kind == kind && !v.xml.is_empty())
        })
        .on_drop(cx.listener(apply))
        .on_drop(cx.listener(move |panel, d: &ProjectDrag, w, cx| {
            if let Some(v) = d.transfer() {
                dropped(panel, &v, w, cx)
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, window, cx| {
                if let Some(index) = this.rows.iter().position(|row| row.id() == clicked) {
                    this.select(index);
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            }),
        )
        .context_menu(move |menu, window, cx| {
            let mut menu = crate::menus::bounded_popup(menu, window);
            let Some(view) = owner.upgrade() else {
                return menu;
            };
            let panel = view.read(cx);
            let Some(target) = panel.organization_target(&id, window) else {
                return menu;
            };
            let place = target.node.node_kind != NodeKind::Item;
            let modify = target.node.node_kind != NodeKind::Root;
            let actions = [
                (Action::CreateFolder, place),
                (Action::Rename, modify),
                (Action::Duplicate, modify),
                (Action::Copy, node_is_item),
                (Action::Cut, modify),
                (Action::Paste, true),
                (Action::MoveUp, modify),
                (Action::MoveDown, modify),
                (Action::Delete, modify),
            ];
            for (action, show) in actions {
                if !show {
                    continue;
                }
                if matches!(action, Action::MoveUp | Action::Delete) {
                    menu = menu.separator();
                }
                let generation = transfers::generation(cx);
                let enabled = panel.organization_available(&target, action, window, cx);
                let owner = owner.clone();
                let target = target.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, _| {
                        popup::action_label(
                            action.label(),
                            enabled && matches!(action, Action::Delete),
                        )
                        .debug_selector(move || format!("library-{}", action.id()))
                    })
                    .accessibility_label(action.label())
                    .disabled(!enabled)
                    .on_click(move |_, window, cx| {
                        _ = owner.update(cx, |this, cx| {
                            if !matches!(action, Action::Paste)
                                || generation == transfers::generation(cx)
                            {
                                this.organization_action(target.clone(), action, window, cx);
                            }
                        });
                    }),
                );
            }
            menu
        })
    }

    pub(super) fn organization_name(&self, node: &Node, cx: &Context<Self>) -> Option<AnyElement> {
        let name = self.organization.rename.as_ref()?;
        if name.target.node.id != node.id
            || name.target.node.revision != node.revision
            || name.target.generation != self.generation
            || self.selected.as_deref() != Some(node.id.as_str())
        {
            return None;
        }
        let field = name.input.entity_id();
        Some(
            div()
                .id("library-inline-rename")
                .debug_selector(|| "library-inline-rename".into())
                .flex_1()
                .min_w_0()
                .h(unit(20.))
                .rounded(unit(4.))
                .border_1()
                .border_color(rgb(palette::FOCUS))
                .bg(rgb(palette::CANVAS))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key.as_str() == "escape"
                        && this.organization.pending.is_none()
                        && this.organization.rename.as_ref().is_some_and(|name| {
                            name.input.entity_id() == field && !name.input.read(cx).is_composing()
                        })
                    {
                        this.organization.rename = None;
                        this.organization.issue = None;
                        window.focus(&this.focus, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                        cx.notify();
                    }
                }))
                .child(
                    Input::new(&name.input)
                        .with_size(Size::XSmall)
                        .h_full()
                        .appearance(false)
                        .readonly(self.organization.pending.is_some())
                        .px(unit(3.))
                        .py_0()
                        .blue_text(TextRole::Body)
                        .aria_label("Library name"),
                )
                .into_any_element(),
        )
    }

    pub(super) fn cancel_host_fields(&mut self, cx: &mut Context<Self>) {
        self.organization.retire_transfers();
        self.organization.rename = None;
        self.organization_retire_prompt(cx);
    }
    pub(super) fn retire_organization(&mut self, cx: &mut Context<Self>) {
        self.organization.pending = None;
        self.organization.retire_transfers();
        self.organization.rename = None;
        self.organization.cut = None;
        self.organization.issue = None;
        self.organization_retire_prompt(cx);
    }

    pub(super) fn store_changed(&mut self, cx: &mut Context<Self>) {
        if self.copy_status(cx).is_some() {
            self.organization.issue = Some("Library changed. Refresh and copy again.".into());
        }
        self.organization.retire_transfers();
        // Refresh only the browser. A stale mounted editor must retain its
        // own baseline, draft and revision for explicit conflict resolution.
        if self.revision.is_some()
            && self.failure.is_none()
            && !self.organization_busy()
            && !self.exchange_pending()
        {
            self.refresh_after_save(cx);
        } else {
            self.cancel_preview();
            cx.notify();
        }
    }

    pub(super) fn copy_status(&self, cx: &App) -> Option<&'static str> {
        (self.organization.copying == Some(transfers::generation(cx)))
            .then_some("Copying library item…")
    }

    pub(super) fn organization_status(&self) -> Option<&str> {
        self.organization.issue.as_deref().or_else(|| {
            self.organization
                .cut
                .as_ref()
                .map(|_| "Paste into a folder to move the selection.")
        })
    }

    #[cfg(test)]
    pub(crate) fn organization_status_text(&self) -> Option<&str> {
        self.organization_status()
    }

    #[cfg(test)]
    pub(crate) fn has_failure(&self) -> bool {
        self.failure.is_some()
    }

    pub(super) fn organization_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.focus.is_focused(window) {
            return false;
        }
        let modifiers = event.keystroke.modifiers;
        let command = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        let action = match event.keystroke.key.as_str() {
            "f2" if modifiers == Modifiers::default() => Action::Rename,
            "c" if command && !modifiers.shift && !modifiers.alt => Action::Copy,
            "x" if command && !modifiers.shift && !modifiers.alt => Action::Cut,
            "v" if command && !modifiers.shift && !modifiers.alt => Action::Paste,
            "escape" if modifiers == Modifiers::default() && self.copy_status(cx).is_some() => {
                self.organization.copying = None;
                // Keep the previous local clip masked after cancellation.
                transfers::reserve(cx);
                cx.notify();
                return true;
            }
            "escape"
                if modifiers == Modifiers::default()
                    && self.organization.pending.is_none()
                    && self.organization.cut.is_some() =>
            {
                self.organization.cut = None;
                self.organization.issue = None;
                cx.notify();
                return true;
            }
            _ => return false,
        };
        let target = self
            .selected_index()
            .and_then(|index| match &self.rows[index] {
                Row::Node { node, .. } => self.organization_target(&node.id, window),
                _ => None,
            });
        if let Some(target) = target {
            if matches!(action, Action::Copy) && self.draft_pending(&target.node.id, cx) {
                self.organization.issue =
                    Some("Finish saving or revert this draft before copying.".into());
                cx.notify();
                return true;
            }
            self.organization_action(target, action, window, cx);
        }
        true
    }

    fn known_node(&self, id: &str) -> Option<&Node> {
        self.roots
            .iter()
            .find(|node| node.id == id)
            .or_else(|| {
                self.rows.iter().find_map(|row| match row {
                    Row::Node { node, .. } if node.id == id => Some(node),
                    _ => None,
                })
            })
            .or_else(|| {
                self.folders
                    .values()
                    .flat_map(|page| &page.entries)
                    .find(|node| node.id == id)
            })
    }

    fn organization_target(&self, id: &str, window: &Window) -> Option<Target> {
        if self.search.host != window.window_handle() {
            return None;
        }
        self.organization_target_for_host(id)
    }

    fn organization_target_for_host(&self, id: &str) -> Option<Target> {
        Some(Target {
            node: self.known_node(id)?.clone(),
            host: self.search.host,
            generation: self.generation,
            store_revision: self.revision?,
        })
    }

    fn move_index(&self, node: &Node, forward: bool) -> Option<u32> {
        let page = self.folders.get(node.parent_id.as_deref()?)?;
        let from = page
            .entries
            .iter()
            .position(|candidate| candidate.id == node.id)?;
        let to = if forward {
            from.checked_add(1)?
        } else {
            from.checked_sub(1)?
        };
        let adjacent = page.entries.get(to)?;
        if node.node_kind != adjacent.node_kind {
            return None;
        }
        u32::try_from(to).ok()
    }

    fn paste_destination(&self, target: &Node, source: &Node) -> Option<&Node> {
        let destination = if target.node_kind == NodeKind::Item {
            self.known_node(target.parent_id.as_deref()?)?
        } else {
            self.known_node(&target.id)?
        };
        if destination.library_type != source.library_type
            || destination.node_kind == NodeKind::Item
            || source.parent_id.as_deref() == Some(destination.id.as_str())
        {
            return None;
        }
        if source.node_kind == NodeKind::Folder {
            let mut ancestor = destination;
            for _ in 0..=64 {
                if ancestor.id == source.id {
                    return None;
                }
                let Some(parent) = ancestor.parent_id.as_deref() else {
                    return (ancestor.node_kind == NodeKind::Root).then_some(destination);
                };
                ancestor = self.known_node(parent)?;
            }
            return None;
        }
        Some(destination)
    }

    /// Loading a copy is independent of the item preview and survives navigation.
    fn fetch_transfer(&mut self, node: &Node, read: TransferRead, cx: &mut Context<Self>) {
        let Some(worker) = &mut self.worker else {
            self.organization.copying = None;
            self.organization.issue = Some("Library unavailable. Refresh and try again.".into());
            return;
        };
        let revision = self.revision;
        let store_identity = self.store_identity.clone();
        let id = node.id.clone();
        let task = worker.run(
            super::Job::Preview {
                node_id: id.clone(),
                node_revision: node.revision,
                target: 0,
                breadcrumb: Vec::new(),
            },
            revision,
        );
        #[cfg(test)]
        let gate = worker.gate.take();
        cx.spawn(async move |panel, cx| {
            let result = task.await;
            #[cfg(test)]
            if let Some(gate) = gate {
                gate.wait().await;
            }
            _ = panel.update(cx, |p, cx| {
                p.complete_transfer(store_identity, revision, &id, read, result, cx);
            });
        })
        .detach();
    }

    pub(super) fn complete_transfer(
        &mut self,
        store_identity: std::rc::Rc<()>,
        revision: Option<u64>,
        id: &str,
        read: TransferRead,
        result: super::Outcome,
        cx: &mut Context<Self>,
    ) {
        if self.worker.is_none()
            || !std::rc::Rc::ptr_eq(&self.store_identity, &store_identity)
            || self.revision != revision
        {
            return;
        }
        // A changed snapshot disqualifies every pending read and warm drag
        // from that store, even when the reporting hover was superseded.
        if matches!(result, super::Outcome::Changed) {
            self.organization.retire_transfers();
            self.organization.issue = Some("Library changed. Please try again.".into());
            if let Some(store) = self.source() {
                store.notify_write(cx);
            }
            return;
        }
        match &read {
            TransferRead::Hover(ticket)
                if !self
                    .organization
                    .prefetch
                    .as_ref()
                    .is_some_and(|active| Rc::ptr_eq(active, ticket)) =>
            {
                return;
            }
            TransferRead::Copy(generation)
                if self.organization.copying != Some(*generation)
                    || *generation != transfers::generation(cx) =>
            {
                return;
            }
            _ => {}
        }
        let preview = match &result {
            super::Outcome::Read {
                data: super::Data::Preview(preview),
                ..
            } if self.failure.is_none()
                && preview.node.id == id
                && preview.payload.node_id == id =>
            {
                preview.as_ref()
            }
            _ => {
                self.organization.retire_transfers();
                self.invalidate_preview(cx);
                self.organization.issue =
                    Some("Library item unavailable. Refresh and try again.".into());
                return;
            }
        };
        match read {
            TransferRead::Hover(_) => {
                self.organization.prefetch = None;
                self.organization.preview(preview);
            }
            TransferRead::Copy(_) => {
                self.organization.copying = None;
                if !self.draft_pending(id, cx)
                    && let Some(value) = Organization::transfer(preview)
                {
                    transfers::copy(value, cx);
                } else {
                    self.organization.issue=Some("Cannot copy this item. Refresh and check its dependencies and pending edits.".into());
                }
            }
        }
        cx.notify();
    }

    fn insert_transfer(
        &mut self,
        target: Target,
        value: &Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !target.current(self, window)
            || !value.valid(cx)
            || value.xml.is_empty()
            || value.kind != target.node.library_type
            || window.has_active_dialog(cx)
            || self.organization.pending.is_some()
        {
            return;
        }
        let parent = if target.node.node_kind == NodeKind::Item {
            let Some(parent) = target.node.parent_id.clone() else {
                return;
            };
            parent
        } else {
            target.node.id.clone()
        };
        self.organization_submit(
            target,
            Mutation::Insert {
                kind: value.kind,
                parent,
                name: value.name.clone(),
                xml: value.xml.clone(),
            },
            cx,
        );
    }
    fn organization_available(
        &self,
        target: &Target,
        action: Action,
        window: &Window,
        cx: &App,
    ) -> bool {
        if self.exchange_pending()
            || self.organization.pending.is_some()
            || !target.current(self, window)
        {
            return false;
        }
        match action {
            Action::CreateFolder => target.node.node_kind != NodeKind::Item,
            Action::Copy => {
                target.node.node_kind == NodeKind::Item && !self.draft_pending(&target.node.id, cx)
            }
            Action::Paste if transfers::has_clipboard_value(cx) => transfers::current(cx)
                .is_some_and(|v| v.kind == target.node.library_type && !v.xml.is_empty()),
            Action::Paste => {
                self.organization.cut_generation == transfers::generation(cx)
                    && self
                        .organization
                        .cut
                        .as_ref()
                        .and_then(|source| self.paste_destination(&target.node, source))
                        .is_some()
            }
            Action::MoveUp => self.move_index(&target.node, false).is_some(),
            Action::MoveDown => self.move_index(&target.node, true).is_some(),
            _ => target.node.node_kind != NodeKind::Root,
        }
    }

    fn organization_action(
        &mut self,
        target: Target,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.organization_available(&target, action, window, cx) || window.has_active_dialog(cx)
        {
            return;
        }
        if self.selected.as_deref() != Some(target.node.id.as_str())
            && let Some(index) = self.rows.iter().position(|row| row.id() == target.node.id)
        {
            self.select(index);
        }
        self.organization.issue = None;
        self.clear_exchange_status();
        match action {
            Action::CreateFolder => {
                self.organization_open_prompt(target, form::Kind::Create, window, cx)
            }
            Action::Rename => self.organization_rename(target, window, cx),
            Action::Copy => {
                self.organization.copying = None;
                self.organization.cut = None;
                if let Some(value) = self.organization.cached(&target.node) {
                    transfers::copy(value.clone(), cx);
                } else {
                    let generation = transfers::reserve(cx);
                    self.organization.copying = Some(generation);
                    self.fetch_transfer(&target.node, TransferRead::Copy(generation), cx);
                }
                cx.notify();
            }
            Action::Cut => {
                transfers::clear(cx);
                self.organization.cut_generation = transfers::generation(cx);
                self.organization.cut = Some(target.node);
                cx.notify();
            }
            Action::Paste => {
                if let Some(value) = transfers::current(cx) {
                    self.insert_transfer(target, &value, window, cx);
                    return;
                }
                let Some(source) = &self.organization.cut else {
                    return;
                };
                let Some(destination) = self.paste_destination(&target.node, source) else {
                    return;
                };
                let command = Mutation::Move {
                    id: source.id.clone(),
                    revision: source.revision,
                    destination: destination.id.clone(),
                    destination_revision: destination.revision,
                };
                self.organization_submit(target, command, cx);
            }
            Action::MoveUp | Action::MoveDown => {
                let Some(index) = self.move_index(&target.node, matches!(action, Action::MoveDown))
                else {
                    return;
                };
                let command = Mutation::Reorder {
                    id: target.node.id.clone(),
                    revision: target.node.revision,
                    index,
                };
                self.organization_submit(target, command, cx);
            }
            Action::Delete => {
                let command = Mutation::PrepareDelete {
                    id: target.node.id.clone(),
                    revision: target.node.revision,
                };
                self.organization_submit(target, command, cx);
            }
            Action::Duplicate => {
                let command = Mutation::Duplicate {
                    id: target.node.id.clone(),
                    revision: target.node.revision,
                };
                self.organization_submit(target, command, cx);
            }
        }
    }

    fn organization_submit(&mut self, target: Target, command: Mutation, cx: &mut Context<Self>) {
        if self.exchange_pending() || self.organization.pending.is_some() {
            return;
        }
        self.organization.invalidate_transfer();
        self.organization.ticket += 1;
        let ticket = self.organization.ticket;
        let store_revision = target.store_revision;
        self.organization.pending = Some(Pending {
            ticket,
            target,
            command: command.clone(),
        });
        cx.emit(MutationRequest {
            ticket,
            store_revision,
            mutation: command,
        });
        cx.notify();
    }

    pub(in crate::workbench) fn organization_pending(&self, ticket: u64) -> bool {
        self.worker.is_some()
            && self
                .organization
                .pending
                .as_ref()
                .is_some_and(|p| p.ticket == ticket)
    }

    pub(in crate::workbench) fn organization_completed(
        &mut self,
        ticket: u64,
        result: Result<MutationResult, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self
            .organization
            .pending
            .take_if(|request| request.ticket == ticket)
        else {
            return;
        };
        let selection_current = pending.target.current(self, window)
            && self.selected.as_deref() == Some(pending.target.node.id.as_str());
        match result {
            Ok(MutationResult::PreparedDelete(ids)) => {
                if selection_current && !window.has_active_dialog(cx) {
                    self.organization_open_prompt(
                        pending.target,
                        form::Kind::Delete(ids),
                        window,
                        cx,
                    );
                }
            }
            Ok(result) => {
                match (&pending.command, &result) {
                    (
                        Mutation::Move {
                            id, destination, ..
                        },
                        MutationResult::Node(node),
                    ) => {
                        if self
                            .organization
                            .cut
                            .as_ref()
                            .is_some_and(|cut| cut.id == *id)
                        {
                            self.organization.cut = None;
                        }
                        if selection_current {
                            self.expanded.insert(destination.clone());
                            self.selected = Some(node.id.clone());
                        }
                    }
                    (
                        Mutation::CreateFolder { parent, .. } | Mutation::Insert { parent, .. },
                        MutationResult::Node(node),
                    ) if selection_current => {
                        self.expanded.insert(parent.clone());
                        self.selected = Some(node.id.clone());
                    }
                    (Mutation::Duplicate { .. }, MutationResult::Node(node))
                        if selection_current =>
                    {
                        self.selected = Some(node.id.clone());
                    }
                    (Mutation::Delete { .. }, MutationResult::Deleted(ids)) => {
                        if self.selected.as_ref().is_some_and(|id| ids.contains(id)) {
                            self.selected = None;
                        }
                        if self
                            .organization
                            .cut
                            .as_ref()
                            .is_some_and(|cut| ids.contains(&cut.id))
                        {
                            self.organization.cut = None;
                        }
                    }
                    _ => {}
                }
                self.organization.issue = None;
                if self.organization.rename.take().is_some() && selection_current {
                    window.focus(&self.focus, cx);
                }
                self.organization_close_prompt(window, cx);
            }
            Err(error) if pending.target.current(self, window) => {
                self.organization.issue = Some(error.to_string());
            }
            Err(_) => {}
        }
        cx.notify();
    }
}
