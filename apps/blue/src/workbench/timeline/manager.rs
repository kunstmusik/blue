//! A Score-frame modal over committed groups and layers. Destructive requests
//! preserve their exact document, revision, and selection until confirmation.
#[cfg(test)]
mod tests;
mod view;
use super::structure::StructureScope;
pub(super) use view::GROUP_TYPES;

use super::{Timeline, TimelineGroup};
use crate::{
    project::ProjectEditor,
    style::{palette, unit},
    workbench::{PanelKey, Workbench, listeners::listen},
};
use blue_data::project::{
    GroupKey, LayerEdit, LayerKey, ProjectOperation, ScoreGroupType, StructureEdit,
};
use gpui_kit::{
    component::{
        WindowExt,
        dialog::DialogId,
        input::{InputEvent, InputState},
    },
    *,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, PartialEq, Eq)]
struct Revision {
    document: String,
    revision: u32,
}

impl Revision {
    fn current(project: &ProjectEditor) -> Option<Self> {
        Some(Self {
            document: project.transport()?.patch.document.clone(),
            revision: project.history()?.document().revision(),
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Scope {
    revision: Revision,
    group: Option<GroupKey>,
    layer: Option<LayerKey>,
}

struct Group {
    key: GroupKey,
    name: String,
    is_track_group: bool,
    layers: Vec<(LayerKey, String)>,
}

impl From<&TimelineGroup> for Group {
    fn from(group: &TimelineGroup) -> Self {
        Self {
            key: group.key.clone(),
            name: group.name.clone(),
            is_track_group: group.kind == "tracks",
            layers: group
                .layers
                .iter()
                .map(|l| (l.key.clone(), l.name.clone()))
                .collect(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Row {
    Group(GroupKey),
    Layer(LayerKey),
}

#[derive(Clone, Copy)]
enum After {
    Keep,
    Group(usize),
    Layer(usize),
    ClearLayer,
}

#[derive(Clone)]
enum Action {
    Edit(StructureEdit, After),
    Remove(Removal),
}

#[derive(Clone)]
struct Removal {
    edit: StructureEdit,
    after: After,
    title: &'static str,
    text: String,
    empty: EmptyGroups,
}

#[derive(Clone)]
enum EmptyGroups {
    None,
    Single(GroupKey, usize),
    Selection,
}

struct Confirmation {
    scope: Scope,
    removal: Removal,
    delete_empty: bool,
}

type NameBuffer = (WeakEntity<InputState>, String);

#[derive(Clone, Default)]
struct RenameGuard(Rc<RefCell<Option<NameBuffer>>>);

impl RenameGuard {
    fn pending(&self, cx: &App) -> bool {
        self.0.borrow().as_ref().is_some_and(|(input, previous)| {
            input.upgrade().is_some_and(|input| {
                let input = input.read(cx);
                input.is_composing() || input.value().as_ref() != previous
            })
        })
    }

    fn bind(&self, rename: Option<&Rename>) {
        *self.0.borrow_mut() = rename.map(|r| (r.input.downgrade(), r.previous.clone()));
    }
}

pub(super) struct OpenManager {
    entity: WeakEntity<Manager>,
    rename: RenameGuard,
}

struct Rename {
    scope: Scope,
    row: Row,
    previous: String,
    input: Entity<InputState>,
    _events: Subscription,
}

struct Manager {
    owner: WeakEntity<Workbench>,
    source: WeakEntity<Timeline>,
    project: Entity<ProjectEditor>,
    host: AnyWindowHandle,
    root: EntityId,
    scope: Scope,
    groups: Vec<Group>,
    dialog: Option<DialogId>,
    confirmation: Option<Confirmation>,
    header_scope: Option<StructureScope>,
    rename: Option<Rename>,
    rename_guard: RenameGuard,
    status: Option<String>,
    focus: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    group_scroll: ScrollHandle,
    layer_scroll: ScrollHandle,
}

impl Timeline {
    pub(in crate::workbench) fn manager_rename_pending(&self, cx: &App) -> bool {
        self.manager
            .as_ref()
            .is_some_and(|m| m.entity.upgrade().is_some() && m.rename.pending(cx))
    }

    pub(super) fn open_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_manager(None, None, window, cx);
    }

    pub(super) fn rename_group(
        &mut self,
        key: GroupKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_manager(Some(key), None, window, cx);
    }

    pub(super) fn confirm_header_removal(
        &mut self,
        scope: StructureScope,
        edit: StructureEdit,
        text: String,
        empty_groups: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let removal = Removal {
            title: if matches!(edit, StructureEdit::RemoveGroup { .. }) {
                "Delete Layer Group?"
            } else {
                "Remove Layers?"
            },
            edit,
            text,
            empty: if empty_groups {
                EmptyGroups::Selection
            } else {
                EmptyGroups::None
            },
            after: After::Keep,
        };
        self.show_manager(None, Some((scope, removal)), window, cx);
    }

    fn show_manager(
        &mut self,
        rename: Option<GroupKey>,
        header: Option<(StructureScope, Removal)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx)
            || !self.curve_host(window, cx)
            || self.project.read(cx).prompt_active()
            || self.settle_timeline_draft_on_press(window, cx)
        {
            return;
        }
        let (Some(revision), Some(root), Some(owner)) = (
            Revision::current(self.project.read(cx)),
            crate::window_content_id(window, cx),
            self.owner.upgrade(),
        ) else {
            return;
        };
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        self.advance_structure_generation();

        let project = self.project.clone();
        let score = cx.entity();
        let source = score.downgrade();
        let rails = owner.read(cx).rails.clone();
        let area = owner
            .read(cx)
            .pane_for(PanelKey::Score, cx)
            .and_then(|pane| {
                rails
                    .read(cx)
                    .host(pane.entity_id().into())
                    .map(|(_, area)| area)
            })
            .unwrap_or_else(|| owner.read(cx).area.clone());
        let rename_guard = RenameGuard::default();
        let manager = cx.new(|cx: &mut Context<Manager>| {
            if header.is_some() {
                cx.observe_in(&score, window, |s, _, w, cx| s.refresh(w, cx))
                    .detach();
            }
            cx.observe_in(&project, window, |s, _, w, cx| s.refresh(w, cx))
                .detach();
            cx.observe_in(&owner, window, |s, _, w, cx| s.refresh(w, cx))
                .detach();
            cx.observe_in(&area, window, |s, _, w, cx| s.refresh(w, cx))
                .detach();
            cx.observe_in(&rails, window, |s, _, w, cx| s.refresh(w, cx))
                .detach();
            cx.observe_window_activation(window, |s, w, cx| {
                if w.is_window_active() {
                    s.refresh(w, cx);
                } else {
                    s.cancel_removal(w, cx);
                }
            })
            .detach();
            Manager {
                owner: owner.downgrade(),
                source,
                project,
                host: window.window_handle(),
                root,
                scope: Scope {
                    revision,
                    group: self.groups.first().map(|g| g.key.clone()),
                    layer: None,
                },
                groups: self.groups.iter().map(Group::from).collect(),
                dialog: None,
                confirmation: None,
                header_scope: header.as_ref().map(|(scope, _)| scope.clone()),
                rename: None,
                rename_guard: rename_guard.clone(),
                status: None,
                focus: cx.focus_handle().tab_stop(true),
                cancel: cx.focus_handle().tab_stop(true),
                confirm: cx.focus_handle().tab_stop(true),
                group_scroll: ScrollHandle::new(),
                layer_scroll: ScrollHandle::new(),
            }
        });
        let view = manager.clone();
        if header.is_some() || rename.is_some() {
            // Kit restores the focus captured at dialog creation. The popup
            // is about to disappear, so return focus to its trigger first.
            window.focus(&self.layer_focus, cx);
        }
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let ok = view.downgrade();
            let cancel = view.downgrade();
            let closed = view.downgrade();
            let rem = window.rem_size();
            crate::style::dialog(dialog)
                .centered()
                .w(unit(760.).to_pixels(rem))
                .h(crate::window_frame::dialog_height(
                    unit(400.)
                        .to_pixels(rem)
                        .min(window.viewport_size().height * 0.92),
                    px(0.),
                    window,
                ))
                .title("Score Manager")
                .pt(unit(12.))
                .pb_0()
                .close_button(false)
                .on_ok(move |_, w, cx| {
                    let _ = ok.update(cx, |s, cx| {
                        if s.confirm.is_focused(w) {
                            s.confirm_removal(w, cx);
                        } else if s.cancel.is_focused(w) {
                            s.cancel_removal(w, cx);
                        } else if s
                            .rename
                            .as_ref()
                            .is_some_and(|r| r.input.focus_handle(cx).is_focused(w))
                        {
                            s.commit_name(w, cx);
                        }
                    });
                    false
                })
                .on_cancel(move |event, w, cx| {
                    cancel
                        .update(cx, |s, cx| {
                            if event.is_keyboard() {
                                s.escape(w, cx)
                            } else {
                                !s.cancel_removal(w, cx) && s.commit_name(w, cx)
                            }
                        })
                        .unwrap_or(true)
                })
                .on_close(move |_, _, cx| {
                    let _ = closed.update(cx, |s, _| {
                        s.dialog = None;
                        s.confirmation = None;
                        s.clear_name();
                    });
                })
                .content({
                    let view = view.clone();
                    move |content, _, _| content.min_h_0().p_0().child(view.clone())
                })
        });
        manager.update(cx, |s, cx| {
            s.dialog = Some(id);
            s.focus.focus(window, cx);
            if let Some((_, removal)) = header {
                s.act(&s.scope.clone(), Action::Remove(removal), window, cx);
            } else if let Some(group) = rename {
                s.pick(&s.scope.clone(), Row::Group(group), true, window, cx);
                if let Some(index) = s.group_index() {
                    s.group_scroll.scroll_to_item(index);
                }
            }
        });
        self.manager = Some(OpenManager {
            entity: manager.downgrade(),
            rename: rename_guard,
        });
    }
}

impl Manager {
    fn in_frame(&self, window: &Window, cx: &App) -> bool {
        window.window_handle() == self.host
            && crate::window_content_id(window, cx) == Some(self.root)
    }

    fn in_score(&self, window: &Window, cx: &App) -> bool {
        self.in_frame(window, cx)
            && self.owner.upgrade().is_some_and(|owner| {
                let owner = owner.read(cx);
                owner.timeline_host(cx) == Some(self.host)
                    && owner
                        .timeline
                        .as_ref()
                        .is_some_and(|t| t.entity_id() == self.source.entity_id())
            })
    }

    fn current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.dialog.is_some()
            && &self.scope == scope
            && self.in_score(window, cx)
            && window.is_window_active()
            && !project.prompt_active()
            && Revision::current(project).as_ref() == Some(&scope.revision)
    }

    fn group_index(&self) -> Option<usize> {
        let key = self.scope.group.as_ref()?;
        self.groups.iter().position(|g| &g.key == key)
    }

    fn layer_index(&self, group: &Group) -> Option<usize> {
        let key = self.scope.layer.as_ref()?;
        group.layers.iter().position(|(k, _)| k == key)
    }

    fn header_current(&self, window: &Window, cx: &App) -> bool {
        self.header_scope.as_ref().is_none_or(|scope| {
            self.source
                .upgrade()
                .is_some_and(|s| s.read(cx).structure_current(scope, window, cx))
        })
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            return;
        }
        if !self.header_current(window, cx) {
            self.close(window, cx);
            return;
        }
        let revision = Revision::current(self.project.read(cx));
        let in_score = self.in_score(window, cx);
        let same_document = revision
            .as_ref()
            .is_some_and(|r| r.document == self.scope.revision.document);
        if in_score && revision.as_ref() == Some(&self.scope.revision) {
            return;
        }
        self.cancel_removal(window, cx);
        if self.in_frame(window, cx) && self.rename_guard.pending(cx) {
            self.status = Some(
                "The score changed. Copy the pending name or press Escape to discard it.".into(),
            );
            cx.notify();
            return;
        }
        if !in_score || !same_document {
            self.close(window, cx);
        } else {
            if self.rename.is_some() {
                self.clear_name();
                self.focus.focus(window, cx);
            }
            self.reload(After::Keep, cx);
        }
    }

    fn clear_name(&mut self) {
        self.rename = None;
        self.rename_guard.bind(None);
    }

    fn reload(&mut self, after: After, cx: &mut Context<Self>) {
        let old_group = self.group_index();
        let old_layer = old_group.and_then(|i| self.layer_index(&self.groups[i]));
        let project = self.project.read(cx);
        let (Some(revision), Some(history)) = (Revision::current(project), project.history())
        else {
            return;
        };
        self.scope.revision = revision;
        self.groups = history
            .document()
            .keyed_score_timeline()
            .iter()
            .map(Group::from)
            .collect();
        let index = match after {
            After::Group(i) => i,
            _ => self.group_index().or(old_group).unwrap_or(0),
        };
        let group = self
            .groups
            .get(index.min(self.groups.len().saturating_sub(1)));
        self.scope.layer = group.and_then(|g| {
            let index = match after {
                After::Group(_) | After::ClearLayer => None,
                After::Layer(i) => Some(i),
                After::Keep => self.layer_index(g).or(old_layer),
            }?;
            g.layers
                .get(index.min(g.layers.len().saturating_sub(1)))
                .map(|(k, _)| k.clone())
        });
        self.scope.group = group.map(|g| g.key.clone());
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirmation = None;
        self.clear_name();
        if let Some(id) = self.dialog.take()
            && self.in_frame(window, cx)
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.cancel_removal(window, cx) {
            return false;
        }
        if let Some(rename) = &self.rename {
            if !rename.input.read(cx).is_composing() {
                self.clear_name();
                self.status = None;
                self.focus.focus(window, cx);
                self.refresh(window, cx);
                cx.notify();
            }
            return false;
        }
        true
    }

    fn pick(
        &mut self,
        scope: &Scope,
        row: Row,
        rename: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirmation.is_some()
            || !self.current(scope, window, cx)
            || self.rename.is_some() && !self.commit_name(window, cx)
        {
            return;
        }
        let name = match &row {
            Row::Group(key) => {
                let Some(group) = self.groups.iter().find(|g| &g.key == key) else {
                    return;
                };
                if self.scope.group.as_ref() != Some(key) {
                    self.scope.group = Some(key.clone());
                    self.scope.layer = None;
                    self.layer_scroll.set_offset(point(px(0.), px(0.)));
                }
                group.name.clone()
            }
            Row::Layer(key) => {
                let Some((_, name)) = self
                    .group_index()
                    .and_then(|i| self.groups[i].layers.iter().find(|(k, _)| k == key))
                else {
                    return;
                };
                self.scope.layer = Some(key.clone());
                name.clone()
            }
        };
        if rename {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
            let events = listen(cx, &input, window, |s, input, event, w, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                    && s.rename.as_ref().is_some_and(|r| &r.input == input)
                {
                    s.commit_name(w, cx);
                }
            });
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.set_selected_range(0..input.text().len(), cx);
            });
            self.rename = Some(Rename {
                scope: self.scope.clone(),
                row,
                previous: name,
                input,
                _events: events,
            });
            self.rename_guard.bind(self.rename.as_ref());
        }
        self.status = None;
        cx.notify();
    }

    fn commit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(rename) = &self.rename else {
            return true;
        };
        let input = rename.input.read(cx);
        if input.is_composing() || !self.current(&rename.scope, window, cx) {
            return false;
        }
        let raw = input.value();
        let name = raw.trim();
        if raw.as_ref() != rename.previous && !name.is_empty() && name != rename.previous {
            let name = name.to_owned();
            let doc = self.project.read(cx).history().unwrap().document();
            let op = match &rename.row {
                Row::Group(key) => {
                    ProjectOperation::Structure(doc.structure_patch(StructureEdit::RenameGroup {
                        group: key.to_opaque_id(),
                        name,
                    }))
                }
                Row::Layer(key) => ProjectOperation::Layer(
                    doc.layer_patch(key.to_opaque_id(), LayerEdit::Rename { name }),
                ),
            };
            self.rename_guard.bind(None);
            if !self.publish(op, After::Keep, window, cx) {
                self.rename_guard.bind(self.rename.as_ref());
                return false;
            }
        }
        self.clear_name();
        self.focus.focus(window, cx);
        cx.notify();
        true
    }

    fn act(&mut self, scope: &Scope, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirmation.is_some()
            || !self.current(scope, window, cx)
            || !self.commit_name(window, cx)
            || !self.current(scope, window, cx)
        {
            return;
        }
        match action {
            Action::Edit(edit, after) => self.structure(edit, after, window, cx),
            Action::Remove(removal) => {
                self.confirmation = Some(Confirmation {
                    scope: scope.clone(),
                    delete_empty: matches!(removal.empty, EmptyGroups::Single(..)),
                    removal,
                });
                self.status = None;
                self.cancel.focus(window, cx);
                cx.notify();
            }
        }
    }

    fn cancel_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.header_scope.is_some() {
            self.close(window, cx);
            return true;
        }
        if self.confirmation.take().is_none() {
            return false;
        }
        self.focus.focus(window, cx);
        cx.notify();
        true
    }

    fn confirm_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.confirmation.take() else {
            return;
        };
        self.focus.focus(window, cx);
        if self.current(&c.scope, window, cx) && self.header_current(window, cx) {
            let mut removal = c.removal;
            if let StructureEdit::RemoveLayers {
                remove_empty_groups,
                ..
            } = &mut removal.edit
            {
                *remove_empty_groups =
                    c.delete_empty && matches!(removal.empty, EmptyGroups::Selection);
            }
            if c.delete_empty
                && let EmptyGroups::Single(group, index) = removal.empty
            {
                self.structure(
                    StructureEdit::RemoveGroup {
                        group: group.to_opaque_id(),
                    },
                    After::Group(index.saturating_sub(1)),
                    window,
                    cx,
                );
            } else {
                self.structure(removal.edit, removal.after, window, cx);
            }
        }
        if self.header_scope.is_some() {
            self.close(window, cx);
            if let Some(message) = &self.status {
                crate::workbench::file_drop::refuse(message, window, cx);
            }
        }
        cx.notify();
    }

    fn structure(
        &mut self,
        edit: StructureEdit,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let patch = history.document().structure_patch(edit);
        self.publish(ProjectOperation::Structure(patch), after, window, cx);
    }

    fn publish(
        &mut self,
        op: ProjectOperation,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.status = None;
        let applied = self.owner.upgrade().is_some_and(|owner| {
            owner.update(cx, |owner, cx| {
                owner.apply_project_command(op.into(), window, cx)
            })
        });
        if applied {
            self.reload(after, cx);
        } else {
            let message = &self.project.read(cx).message;
            self.status = Some(if message.is_empty() {
                "Finish the pending edit, then try again.".into()
            } else {
                message.clone()
            });
            cx.notify();
        }
        applied
    }
}
