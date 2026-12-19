//! The main workbench owns floating membership, pending transfers and return
//! locations. A frame hosts the same pane entities in its own Kit dock.
use super::{Workbench, locations::locate, origin::Origin};
use gpui_kit::{component::dock::*, *};
use std::collections::BTreeMap;

pub(super) struct Frame {
    pub(super) owner: WeakEntity<Workbench>,
    pub(super) area: Entity<DockArea>,
    pub(super) focus: FocusHandle,
    pub(super) action_subscriptions: Vec<Subscription>,
}

impl Frame {
    fn new(
        owner: WeakEntity<Workbench>,
        main: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (area, skin) = DockSkin::dock_area("floating-workbench", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        let mut frame = Self {
            owner,
            area,
            focus: cx.focus_handle(),
            action_subscriptions: Vec::new(),
        };
        frame.install_actions(window, cx);
        let content = cx.entity_id();
        let owner = frame.owner.clone();
        let area = frame.area.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if crate::window_content_id(window, cx) != Some(content) {
                return true;
            }
            let handle = window.window_handle();
            let Some(workbench) = owner.upgrade() else {
                return true;
            };
            if !workbench.read(cx).frames.contains_window(handle) {
                return true;
            }
            let Some(area) = area.upgrade() else {
                return true;
            };
            let members = center_members(area.read(cx));
            let owner = owner.clone();
            // The child is leased during this callback. Draft settlement may
            // need to enter it, so authorize after the native callback exits.
            cx.spawn(async move |cx| {
                cx.update(|cx| {
                    with_main(&owner, main, cx, |this, window, cx| {
                        this.close_frame_if_current(handle, Some(&members), window, cx);
                    });
                })
            })
            .detach();
            false
        });
        frame
    }
}

fn with_main<R>(
    owner: &WeakEntity<Workbench>,
    main: AnyWindowHandle,
    cx: &mut App,
    action: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) -> R,
) -> Option<R> {
    let owner = owner.upgrade()?;
    main.update(cx, |_, window, cx| {
        (crate::window_content_id(window, cx) == Some(owner.entity_id()))
            .then(|| owner.update(cx, |this, cx| action(this, window, cx)))
    })
    .ok()
    .flatten()
}

struct Pending {
    panel: PanelId,
    group: bool,
    from_rail: bool,
    active: PanelId,
    origins: Vec<(PanelId, Origin)>,
}

impl Pending {
    fn same_source(&self, other: &Self) -> bool {
        self.from_rail == other.from_rail
            && self.active == other.active
            && self.origins.len() == other.origins.len()
            && self
                .origins
                .iter()
                .zip(&other.origins)
                .all(|((id, origin), (other_id, other))| {
                    id == other_id
                        && origin.slot == other.slot
                        && origin.peers == other.peers
                        && origin.active == other.active
                })
    }
}

struct Hosted {
    handle: AnyWindowHandle,
    content: EntityId,
    area: Entity<DockArea>,
    origins: Vec<(PanelId, Origin)>,
    _closed: Subscription,
}

#[derive(Default)]
pub(super) struct Frames {
    next_request: u64,
    pending: BTreeMap<u64, Pending>,
    live: Vec<Hosted>,
    closed: Vec<(PanelId, Origin)>,
}

impl Frames {
    pub(super) fn host(&self, id: PanelId) -> Option<(AnyWindowHandle, Entity<DockArea>)> {
        self.live
            .iter()
            .find(|frame| frame.origins.iter().any(|(panel, _)| *panel == id))
            .map(|frame| (frame.handle, frame.area.clone()))
    }

    pub(super) fn owns_content(&self, window: &Window, cx: &App) -> bool {
        self.live.iter().any(|frame| {
            frame.handle == window.window_handle()
                && crate::window_content_id(window, cx) == Some(frame.content)
        })
    }

    pub(super) fn contains_window(&self, handle: AnyWindowHandle) -> bool {
        self.live.iter().any(|frame| frame.handle == handle)
    }

    pub(super) fn parked_origins(&self) -> Vec<(PanelId, Origin)> {
        self.live
            .iter()
            .flat_map(|frame| frame.origins.iter())
            .chain(self.closed.iter())
            .cloned()
            .collect()
    }

    pub(super) fn closed_origin(&self, id: PanelId) -> Option<Origin> {
        self.closed
            .iter()
            .find(|(panel, _)| *panel == id)
            .map(|(_, origin)| origin.clone())
    }

    pub(super) fn forget_reopened(&mut self, area: &DockArea) {
        self.closed
            .retain(|(panel, _)| locate(area, *panel).is_none());
    }

    fn index(&self, handle: AnyWindowHandle) -> Option<usize> {
        self.live.iter().position(|frame| frame.handle == handle)
    }
}

fn center_members(area: &DockArea) -> Vec<PanelId> {
    area.layout(DockPlacement::Center)
        .into_iter()
        .flat_map(PaneTree::panels)
        .collect()
}

fn group_members(area: &DockArea, id: PanelId, group: bool) -> Option<Vec<PanelId>> {
    let origin = Origin::capture(area, id)?;
    Some(if group { origin.peers } else { vec![id] })
}

impl Workbench {
    // Project commands can replace editor entities when a draft is applied.
    // The main window's focus alone cannot tell which child owns the caret.
    pub(super) fn detached_draft_handles(&self, cx: &App) -> Vec<(PanelId, FocusHandle)> {
        use super::registry::PanelKey;
        if self.frames.live.is_empty() {
            return Vec::new();
        }
        let super::Playback::Project(p) = &self.playback else {
            return Vec::new();
        };
        let Some(draft) = p.read(cx).draft.as_ref() else {
            return Vec::new();
        };
        [
            (PanelKey::Details, Some(&draft.title)),
            (PanelKey::ScoreEditor, Some(&draft.score)),
            (PanelKey::Orchestra, draft.body.as_ref()),
        ]
        .into_iter()
        .filter_map(|(key, editor)| {
            let id = self.pane_for(key, cx)?.entity_id().into();
            self.frames.host(id)?;
            Some((id, editor?.focus_handle(cx)))
        })
        .collect()
    }

    pub(super) fn restore_draft_focus(
        &self,
        previous: Vec<(PanelId, FocusHandle)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if previous.is_empty() {
            return;
        }
        for (id, next) in self.detached_draft_handles(cx) {
            if let Some((_, old)) = previous.iter().find(|(panel, _)| *panel == id)
                && old != &next
                && self.active_panel(id, cx)
            {
                self.in_panel_window(id, window, cx, |w, cx| {
                    if old.is_focused(w) {
                        w.focus(&next, cx);
                    }
                });
            }
        }
    }

    fn frame_prompt_active(&self, cx: &App) -> bool {
        matches!(&self.playback,super::Playback::Project(project) if project.read(cx).prompt_active())
    }

    // Do not remove the native owner of a pending draft decision. A reply
    // must settle against the same project and source window that asked.
    pub(super) fn settle_frame_change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        !self.frame_prompt_active(cx) && self.settle_timeline_edits(window, cx)
    }

    fn prepare_float(&self, panel: PanelId, group: bool, cx: &App) -> Option<Pending> {
        let area = self.area.read(cx);
        if area.is_locked() {
            return None;
        }
        let (from_rail, origin, origins) = if let Some(origin) = Origin::capture(area, panel) {
            let ids = if group {
                origin.peers.clone()
            } else {
                vec![panel]
            };
            let origins = ids
                .into_iter()
                .map(|id| Some((id, Origin::capture(area, id)?)))
                .collect::<Option<Vec<_>>>()?;
            (false, origin, origins)
        } else {
            let rails = self.rail_origins(cx);
            let origin = rails.iter().find(|(id, _)| *id == panel)?.1.clone();
            let mut origins: Vec<_> = rails
                .into_iter()
                .filter(|(id, candidate)| {
                    *id == panel
                        || (group
                            && candidate.slot.node == origin.slot.node
                            && candidate.slot.placement == origin.slot.placement)
                })
                .collect();
            origins.sort_by_key(|(id, candidate)| {
                origin
                    .peers
                    .iter()
                    .position(|peer| peer == id)
                    .unwrap_or(candidate.slot.index)
            });
            (true, origin, origins)
        };
        if !origins.iter().all(|(id, _)| {
            self.pane_by_id(*id)
                .is_some_and(|pane| pane.read(cx).key.closable())
        }) {
            return None;
        }
        let group_active = self
            .slideout(cx)
            .filter(|_| from_rail)
            .map_or(origin.active, |(id, _, _, _)| id);
        let active = if group && origins.iter().any(|(id, _)| *id == group_active) {
            group_active
        } else {
            panel
        };
        Some(Pending {
            panel,
            group,
            from_rail,
            active,
            origins,
        })
    }

    pub(super) fn float_panels(
        &mut self,
        id: PanelId,
        group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) {
            return;
        }
        let Some(before) = self.prepare_float(id, group, cx) else {
            return;
        };
        if !self.settle_frame_change(window, cx) {
            return;
        }
        let Some(request) = self.prepare_float(id, group, cx) else {
            return;
        };
        if !before.same_source(&request) {
            return;
        }
        if self.frames.pending.values().any(|other| {
            other
                .origins
                .iter()
                .any(|(id, _)| request.origins.iter().any(|(candidate, _)| candidate == id))
        }) {
            return;
        }
        let Some(tab) = self.pane_by_id(request.active) else {
            return;
        };
        let title = tab.read(cx).title;
        let landscape = request.origins[0].1.slot.placement == DockPlacement::Bottom;
        let frame_size = if landscape {
            // Electron's 760 × 280 macOS frame includes its title bar.
            // GPUI sizes the client area in logical pixels.
            size(px(760.), px(248.))
        } else {
            size(px(800.), px(540.))
        };
        let display = window.display(cx).map(|display| display.id());
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                display, frame_size, cx,
            ))),
            display_id: display,
            focus: false,
            ..Default::default()
        };
        let serial = self.frames.next_request;
        self.frames.next_request += 1;
        self.frames.pending.insert(serial, request);
        let owner = cx.weak_entity();
        let main = self.main_window;
        let open = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| Frame::new(owner, main, window, cx))
        });
        cx.spawn(async move |owner, cx| {
            let result = open.await;
            cx.update(move |cx| match result {
                Ok((handle, frame)) => {
                    let content = frame.entity_id();
                    let transferred = with_main(&owner, main, cx, |this, window, cx| {
                        this.complete_float(serial, handle, frame, window, cx)
                    })
                    .unwrap_or(false);
                    if !transferred {
                        remove_frame(handle, content, cx);
                    }
                }
                Err(error) => {
                    with_main(&owner, main, cx, |this, window, cx| {
                        if this.frames.pending.remove(&serial).is_some() {
                            super::files::alert(
                                &format!("Could not open the floating window: {error}"),
                                window,
                                cx,
                            );
                        }
                    });
                }
            });
        })
        .detach();
    }

    fn complete_float(
        &mut self,
        serial: u64,
        handle: AnyWindowHandle,
        frame: Entity<Frame>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut request) = self.frames.pending.remove(&serial) else {
            return false;
        };
        // This is a reply to an earlier open. A later draft is never
        // published by the completion of an old drag or menu action.
        if self.frame_prompt_active(cx)
            || self.timeline_renaming(cx)
            || self.property_draft(cx)
            || self.score_editor_draft(cx)
            || !self
                .prepare_float(request.panel, request.group, cx)
                .is_some_and(|current| request.same_source(&current))
        {
            return false;
        }
        let Some(panes) = request
            .origins
            .iter()
            .map(|(id, _)| self.pane_by_id(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let area = frame.read(cx).area.clone();
        let content = frame.entity_id();
        let owner = cx.weak_entity();
        let main = self.main_window;
        let active = request.active;
        let mut parked = self.frames.parked_origins();
        parked.extend(self.rail_origins(cx));
        for (id, origin) in &mut request.origins {
            origin.remember_siblings(*id, &parked);
        }
        let moved = handle
            .update(cx, |_, child, cx| {
                if crate::window_content_id(child, cx) != Some(content) {
                    return false;
                }
                if request.from_rail {
                    for (id, _) in &request.origins {
                        self.release_rail(*id, cx);
                    }
                } else {
                    self.area.update(cx, |area, cx| {
                        area.set_zoomed_out(window, cx);
                        for pane in &panes {
                            area.remove_panel(pane.clone(), window, cx);
                        }
                    });
                }
                area.update(cx, |area, cx| {
                    let mut tabs = DockLayout::tabs();
                    for pane in panes {
                        tabs = tabs.panel_view(panel_handle(pane), cx);
                    }
                    let index = request
                        .origins
                        .iter()
                        .position(|(id, _)| *id == active)
                        .unwrap_or(0);
                    area.set_center(tabs.active_index(index), child, cx);
                });
                true
            })
            .unwrap_or(false);
        if !moved {
            return false;
        }
        let activation_owner = owner.clone();
        let closed = cx.on_window_closed(move |cx, id| {
            if id != handle.window_id() {
                return;
            }
            let owner = owner.clone();
            cx.defer(move |cx| {
                with_main(&owner, main, cx, |this, _, cx| {
                    if let Some(index) = this.frames.index(handle) {
                        let frame = this.frames.live.remove(index);
                        this.frames.closed.extend(frame.origins);
                        this.frames_changed(cx);
                        cx.notify();
                    }
                });
            });
        });
        self.frames
            .closed
            .retain(|(id, _)| !request.origins.iter().any(|(panel, _)| panel == id));
        self.frames.live.push(Hosted {
            handle,
            content,
            area,
            origins: request.origins,
            _closed: closed,
        });
        frame.update(cx, |_, cx| cx.notify());
        self.frames_changed(cx);
        self.clean_docks(window, cx);
        cx.notify();
        cx.defer(move |cx| {
            if activation_owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).frames.contains_window(handle))
            {
                let _ = handle.update(cx, |_, window, cx| {
                    if crate::window_content_id(window, cx) == Some(content) {
                        let _ = activation_owner.update(cx, |owner, cx| {
                            if owner.frames.host(active).is_some_and(|(h, _)| h == handle) {
                                owner.focus_panel(active, window, cx);
                            }
                        });
                        window.activate_window();
                    }
                });
            }
        });
        true
    }

    pub(super) fn dock_floating(
        &mut self,
        id: PanelId,
        group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.take_floating_group(id, group, true, window, cx);
    }

    pub(super) fn close_floating(
        &mut self,
        id: PanelId,
        group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.take_floating_group(id, group, false, window, cx);
    }

    fn take_floating_group(
        &mut self,
        id: PanelId,
        group: bool,
        dock: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) {
            return;
        }
        let Some((handle, area)) = self.frames.host(id) else {
            return;
        };
        let Some(members) = group_members(area.read(cx), id, group) else {
            return;
        };
        if !self.settle_frame_change(window, cx)
            || group_members(area.read(cx), id, group).as_ref() != Some(&members)
        {
            return;
        }
        self.take_floating(handle, &members, dock, window, cx);
    }

    pub(super) fn close_frame(
        &mut self,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_frame_if_current(handle, None, window, cx);
    }

    fn close_frame_if_current(
        &mut self,
        handle: AnyWindowHandle,
        expected: Option<&[PanelId]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) {
            return;
        }
        let Some(index) = self.frames.index(handle) else {
            return;
        };
        let area = self.frames.live[index].area.clone();
        let members = center_members(area.read(cx));
        if expected.is_some_and(|expected| expected != members)
            || !self.settle_frame_change(window, cx)
            || center_members(area.read(cx)) != members
        {
            return;
        }
        self.take_floating(handle, &members, false, window, cx);
    }

    fn take_floating(
        &mut self,
        handle: AnyWindowHandle,
        members: &[PanelId],
        dock: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.frames.index(handle) else {
            return;
        };
        let frame = &self.frames.live[index];
        let Some(tabs) = members
            .iter()
            .map(|id| {
                let pane = self.pane_by_id(*id)?;
                if (!dock && !pane.read(cx).key.closable())
                    || locate(self.area.read(cx), *id).is_some()
                {
                    return None;
                }
                let (_, origin) = frame.origins.iter().find(|(panel, _)| panel == id)?;
                Some((pane, origin.clone()))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let area = frame.area.clone();
        let content = frame.content;
        let empty = handle
            .update(cx, |_, child, cx| {
                if crate::window_content_id(child, cx) != Some(content) {
                    return None;
                }
                area.update(cx, |area, cx| {
                    if members.iter().any(|id| locate(area, *id).is_none()) {
                        return None;
                    }
                    for (pane, _) in &tabs {
                        area.remove_panel(pane.clone(), child, cx);
                    }
                    let empty = center_members(area).is_empty();
                    if empty {
                        child.remove_window();
                    }
                    Some(empty)
                })
            })
            .ok()
            .flatten();
        let Some(empty) = empty else {
            return;
        };
        self.frames.live[index]
            .origins
            .retain(|(id, _)| !members.contains(id));
        if empty {
            self.frames.live.remove(index);
        }

        if dock {
            let focused = self.area.update(cx, |area, cx| {
                for (pane, origin) in &tabs {
                    origin.restore(pane, area, window, cx);
                }
                for (pane, origin) in tabs.iter().rev() {
                    area.select_panel(
                        return_focus(area, pane.entity_id().into(), origin, members),
                        window,
                        cx,
                    );
                }
                tabs.first().map(|(pane, origin)| {
                    return_focus(area, pane.entity_id().into(), origin, members)
                })
            });
            self.frames_changed(cx);
            self.clean_docks(window, cx);
            if let Some(active) = focused {
                self.focus_panel(active, window, cx);
                window.activate_window();
            }
        } else {
            self.frames.closed.extend(
                tabs.into_iter()
                    .map(|(pane, origin)| (pane.entity_id().into(), origin)),
            );
            self.frames_changed(cx);
        }
        cx.notify();
    }

    pub(super) fn reset_frames(&mut self, cx: &mut App) {
        self.frames.pending.clear();
        self.frames.closed.clear();
        for frame in self.frames.live.drain(..) {
            remove_frame(frame.handle, frame.content, cx);
        }
    }
}

fn return_focus(
    area: &DockArea,
    returned: PanelId,
    origin: &Origin,
    members: &[PanelId],
) -> PanelId {
    if !members.contains(&origin.active) {
        return returned;
    }
    match (locate(area, returned), locate(area, origin.active)) {
        (Some(slot), Some(active)) if slot.node == active.node => origin.active,
        _ => returned,
    }
}

fn remove_frame(handle: AnyWindowHandle, content: EntityId, cx: &mut App) {
    let _ = handle.update(cx, |_, window, cx| {
        if crate::window_content_id(window, cx) == Some(content) {
            window.remove_window();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::locate;
    use crate::{
        test_support::{TARGETS, open_score},
        workbench::locations::selected,
    };
    use gpui_kit::{self as gpui, TestAppContext, component::dock::DockPlacement};

    #[gpui::test]
    fn reset_cancels_a_pending_frame_before_it_detaches_its_source(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        let slot = view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let slot = locate(this.area.read(cx), this.output).unwrap();
                this.float_panels(this.output, false, window, cx);
                assert_eq!(this.frames.pending.len(), 1);
                this.reset_frames(cx);
                slot
            })
        });
        view.run_until_parked();
        view.update(|_, cx| {
            let this = shell.read(cx);
            assert_eq!(cx.windows().len(), 1);
            assert!(this.frames.host(this.output).is_none());
            assert_eq!(locate(this.area.read(cx), this.output), Some(slot));
        });
    }

    #[gpui::test]
    fn partial_dock_returns_to_a_reconstructed_split_and_restores_active_tab(
        cx: &mut TestAppContext,
    ) {
        use crate::workbench::registry::PanelKey;

        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        let (editor, details, output) = view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let editor = this
                    .pane_for(PanelKey::ScoreEditor, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                let details = this
                    .pane_for(PanelKey::Details, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                this.move_panels(this.output, true, DockPlacement::Right, window, cx);
                this.area
                    .update(cx, |area, cx| area.select_panel(editor, window, cx));
                (editor, details, this.output)
            })
        });
        view.run_until_parked();
        let origin = view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let origin = locate(this.area.read(cx), editor).unwrap();
                this.float_panels(output, true, window, cx);
                origin
            })
        });
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                assert!(this.frames.host(editor).is_some());
                assert!(locate(this.area.read(cx), editor).is_none());
                this.dock_floating(output, false, window, cx);
            })
        });
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let slot = locate(this.area.read(cx), output).unwrap();
                assert_eq!(slot.placement, origin.placement);
                assert_ne!(slot.node, origin.node);
                assert_ne!(slot.node, locate(this.area.read(cx), details).unwrap().node);
                assert!(this.frames.host(editor).is_some());
                assert!(this.frames.host(output).is_none());
                this.dock_floating(editor, true, window, cx);
            })
        });
        view.run_until_parked();
        view.update(|_, cx| {
            let area = shell.read(cx).area.read(cx);
            let editor_slot = locate(area, editor).unwrap();
            let output_slot = locate(area, output).unwrap();
            assert_eq!(editor_slot.node, output_slot.node);
            assert_eq!((editor_slot.index, output_slot.index), (0, 1));
            assert!(selected(area, editor));
            assert_eq!(cx.windows().len(), 1);
        });
    }
}
