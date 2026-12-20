//! User-store organization only. Workbench authorizes writes against open
//! library drafts; repository operations own transactional validation.
mod form;
mod mutation;

pub(in crate::workbench) use mutation::{Mutation, MutationRequest, MutationResult};

use super::{Libraries, Row};
use crate::style::{palette, unit};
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
    issue: Option<String>,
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
            Self::Cut => "cut",
            Self::Paste => "paste",
            Self::MoveUp => "move-up",
            Self::MoveDown => "move-down",
            Self::Delete => "delete",
        }
    }
}

impl Libraries {
    pub(super) fn organization_row(
        &self,
        row: Stateful<Div>,
        node: &Node,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let id = node.id.clone();
        let clicked = id.clone();
        row.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, window, cx| {
                if let Some(index) = this.rows.iter().position(|row| row.id() == clicked) {
                    this.select(index);
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            }),
        )
        .context_menu(move |mut menu, window, cx| {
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
                let enabled = panel.organization_available(&target, action, window);
                let owner = owner.clone();
                let target = target.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .debug_selector(move || format!("library-{}", action.id()))
                            .when(matches!(action, Action::Delete), |row| {
                                row.text_color(rgb(palette::DANGER))
                            })
                            .child(action.label())
                    })
                    .accessibility_label(action.label())
                    .disabled(!enabled)
                    .on_click(move |_, window, cx| {
                        _ = owner.update(cx, |this, cx| {
                            this.organization_action(target.clone(), action, window, cx);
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
                        .text_size(unit(13.))
                        .aria_label("Library name"),
                )
                .into_any_element(),
        )
    }

    pub(super) fn cancel_host_fields(&mut self, cx: &mut Context<Self>) {
        self.organization.rename = None;
        self.organization_retire_prompt(cx);
    }
    pub(super) fn retire_organization(&mut self, cx: &mut Context<Self>) {
        self.organization.pending = None;
        self.organization.rename = None;
        self.organization.cut = None;
        self.organization.issue = None;
        self.organization_retire_prompt(cx);
    }

    pub(super) fn organization_status(&self) -> Option<&str> {
        self.organization.issue.as_deref().or_else(|| {
            self.organization
                .cut
                .as_ref()
                .map(|_| "Paste into a folder to move the selection.")
        })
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
            "x" if command && !modifiers.shift && !modifiers.alt => Action::Cut,
            "v" if command && !modifiers.shift && !modifiers.alt => Action::Paste,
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
        Some(Target {
            node: self.known_node(id)?.clone(),
            host: window.window_handle(),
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

    fn organization_available(&self, target: &Target, action: Action, window: &Window) -> bool {
        if self.organization.pending.is_some() || !target.current(self, window) {
            return false;
        }
        match action {
            Action::CreateFolder => target.node.node_kind != NodeKind::Item,
            Action::Paste => self
                .organization
                .cut
                .as_ref()
                .and_then(|source| self.paste_destination(&target.node, source))
                .is_some(),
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
        if !self.organization_available(&target, action, window) || window.has_active_dialog(cx) {
            return;
        }
        if self.selected.as_deref() != Some(target.node.id.as_str())
            && let Some(index) = self.rows.iter().position(|row| row.id() == target.node.id)
        {
            self.select(index);
        }
        self.organization.issue = None;
        match action {
            Action::CreateFolder => {
                self.organization_open_prompt(target, form::Kind::Create, window, cx)
            }
            Action::Rename => self.organization_rename(target, window, cx),
            Action::Cut => {
                self.organization.cut = Some(target.node);
                cx.notify();
            }
            Action::Paste => {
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
        if self.organization.pending.is_some() {
            return;
        }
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
                    (Mutation::CreateFolder { parent, .. }, MutationResult::Node(node))
                        if selection_current =>
                    {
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
