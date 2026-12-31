//! The main workbench owns floating membership, pending transfers and return
//! locations. A frame hosts the same pane entities in its own Kit dock.
use super::{Workbench, locations::locate, origin::Origin, preferences::tree::Node};
use crate::window_layout::bounds;
use gpui_kit::{
    component::{dock::*, input::EditorState},
    *,
};
use std::collections::BTreeMap;

pub(super) struct Frame {
    pub(super) owner: WeakEntity<Workbench>,
    pub(super) area: Entity<DockArea>,
    pub(super) focus: FocusHandle,
    pub(super) action_subscriptions: Vec<Subscription>,
    geometry: bounds::Geometry,
}

impl Frame {
    fn new(
        owner: WeakEntity<Workbench>,
        main: AnyWindowHandle,
        requested_size: Option<Size<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let area = super::dock_strip::area("floating-workbench", window, cx);
        let mut frame = Self {
            owner,
            area,
            focus: cx.focus_handle(),
            action_subscriptions: Vec::new(),
            geometry: bounds::Geometry::new(window, requested_size, cx),
        };
        frame.install_actions(window, cx);
        let content = cx.entity_id();
        let host = window.window_handle();
        frame.action_subscriptions.extend([
            cx.observe_window_bounds(window, Self::geometry_changed),
            cx.observe_window_display(window, Self::geometry_changed),
            cx.subscribe_in(
                &frame.area,
                window,
                move |this, _, event: &DockEvent, window, cx| {
                    if matches!(event, DockEvent::LayoutChanged) {
                        this.schedule_geometry(host, cx);
                        if crate::window_content_id(window, cx) == Some(content)
                            && let Some(owner) = this.registered_owner(window, cx)
                        {
                            owner.update(cx, |w, cx| w.show_pending_generation(window, cx));
                        }
                    }
                },
            ),
        ]);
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

    fn geometry_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::window_content_id(window, cx) == Some(cx.entity_id())
            && self.geometry.refresh(window, cx)
        {
            self.schedule_geometry(window.window_handle(), cx);
        }
    }

    fn schedule_geometry(&self, host: AnyWindowHandle, cx: &mut App) {
        let owner = self.owner.clone();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |owner, cx| {
                if owner.frames.contains_window(host) {
                    owner.schedule_layout(cx);
                }
            });
        });
    }
}

pub(super) fn with_main<R>(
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
    view: WeakEntity<Frame>,
    origins: Vec<(PanelId, Origin)>,
    _closed: Subscription,
}

pub(super) struct FrameLayout {
    pub(super) bounds: [f32; 4],
    pub(super) display: Option<String>,
    pub(super) inset: [f32; 2],
    pub(super) tree: Node,
    pub(super) origins: Vec<(PanelId, Origin)>,
}

#[derive(Default)]
pub(super) struct Frames {
    next_request: u64,
    pending: BTreeMap<u64, Pending>,
    restoring: BTreeMap<u64, FrameLayout>,
    live: Vec<Hosted>,
    closed: Vec<(PanelId, Origin)>,
}

impl Frames {
    pub(super) fn pending(&self) -> bool {
        !self.pending.is_empty() || !self.restoring.is_empty()
    }

    pub(super) fn restoring(&self, id: PanelId) -> bool {
        self.restoring
            .values()
            .any(|layout| layout.origins.iter().any(|(panel, _)| *panel == id))
    }

    pub(super) fn layouts(&self, scale: f32, cx: &App) -> Option<Vec<FrameLayout>> {
        if self.pending() {
            return None;
        }
        self.live
            .iter()
            .map(|frame| {
                let area = frame.area.read(cx);
                let members = center_members(area);
                if members.len() != frame.origins.len()
                    || frame.origins.iter().any(|(id, _)| !members.contains(id))
                {
                    return None;
                }
                let view = frame.view.upgrade()?;
                let geometry = &view.read(cx).geometry;
                bounds::valid(geometry.outer).then_some(FrameLayout {
                    bounds: geometry.outer,
                    display: geometry.display.clone(),
                    inset: geometry.inset,
                    tree: Node::capture(area, DockPlacement::Center, scale, cx)?,
                    origins: frame.origins.clone(),
                })
            })
            .collect()
    }

    pub(super) fn remember_closed(&mut self, origins: Vec<(PanelId, Origin)>) {
        self.closed
            .retain(|(id, _)| !origins.iter().any(|(panel, _)| panel == id));
        self.closed.extend(origins);
    }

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

    pub(super) fn control_windows(&self) -> impl Iterator<Item = AnyWindowHandle> + '_ {
        self.live.iter().map(|frame| frame.handle)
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

/// Where a draft editor is shown.
#[derive(Clone, PartialEq)]
pub(super) enum DraftHost {
    Panel(PanelId),
    Track(String),
}

impl Workbench {
    // Project commands can replace editor entities when a draft is applied.
    // The main window's focus alone cannot tell which child owns the caret.
    pub(super) fn detached_draft_editors(&self, cx: &App) -> Vec<(DraftHost, Entity<EditorState>)> {
        use super::registry::PanelKey;
        let super::Playback::Project(p) = &self.playback else {
            return Vec::new();
        };
        let p = p.read(cx);
        let Some(draft) = p.draft.as_ref() else {
            return Vec::new();
        };
        let tracks = self.track_editors.views().filter_map(|(track, view)| {
            let tab = p.tab_of(track);
            let editor = if tab == crate::project::InstrumentTab::Udo {
                view.read(cx).opcodes.read(cx).editor()
            } else {
                p.editor_of(track, tab).cloned()
            };
            Some((DraftHost::Track(track.clone()), editor?))
        });
        if self.frames.live.is_empty() {
            return tracks.collect();
        }
        [
            (PanelKey::ProjectProperties, Some(draft.title.clone())),
            (PanelKey::ScoreEditor, Some(draft.score.clone())),
            (PanelKey::Orchestra, self.orchestra_editor(p, cx)),
            (
                PanelKey::Opcodes,
                self.opcodes
                    .as_ref()
                    .and_then(|view| view.read(cx).editor()),
            ),
        ]
        .into_iter()
        .chain(PanelKey::PROJECT_CODE.into_iter().map(|key| {
            let editor = key
                .project_code()
                .and_then(|field| p.project_code_editor(field))
                .cloned();
            (key, editor)
        }))
        .filter_map(|(key, editor)| {
            let id = self.pane_for(key, cx)?.entity_id().into();
            self.frames.host(id)?;
            Some((DraftHost::Panel(id), editor?))
        })
        .chain(tracks)
        .collect()
    }

    pub(super) fn restore_draft_focus(
        &self,
        previous: Vec<(DraftHost, Entity<EditorState>)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if previous.is_empty() {
            return;
        }
        for (host, next) in self.detached_draft_editors(cx) {
            let Some((_, old)) = previous.iter().find(|(before, _)| *before == host) else {
                continue;
            };
            if old == &next {
                continue;
            }
            // Kit's automatic focus listener was installed in the creation
            // window. Also start the caret in this host.
            let follow = |w: &mut Window, cx: &mut App| {
                if old.focus_handle(cx).is_focused(w) {
                    next.update(cx, |editor, cx| editor.focus(w, cx));
                }
            };
            match &host {
                DraftHost::Panel(id) if self.active_panel(*id, cx) => {
                    self.in_panel_window(*id, window, cx, |w, cx| follow(w, cx));
                }
                DraftHost::Panel(_) => {}
                DraftHost::Track(track) => {
                    let Some(handle) = self.track_editors.handle(track) else {
                        continue;
                    };
                    if handle == window.window_handle() {
                        follow(window, cx);
                    } else {
                        _ = handle.update(cx, |_, w, cx| follow(w, cx));
                    }
                }
            }
        }
    }

    fn prompt_owner(&self) -> EntityId {
        match &self.playback {
            super::Playback::Project(editor) => editor.entity_id(),
            super::Playback::Editor(source, _) | super::Playback::SourceOnly(source) => {
                source.entity_id()
            }
        }
    }

    pub(crate) fn recovery_prompt_key(window: &mut Window, cx: &mut App) -> Option<EntityId> {
        if let Some(owner) = super::file_drop::window_owner(window, cx) {
            let shell = owner.read(cx);
            if shell.retired
                || shell.picking
                || shell.frame_prompt_active(cx)
                || shell.script_prompt_open(cx)
            {
                return None;
            }
            return Some(shell.prompt_owner());
        }
        let root = window.root::<component::Root>().flatten()?;
        let content = crate::window_content(root.read(cx), cx);
        if let Ok(welcome) = content.clone().downcast::<crate::welcome::Welcome>()
            && welcome.read(cx).picking
        {
            return None;
        }
        Some(content.entity_id())
    }

    pub(super) fn frame_prompt_active(&self, cx: &App) -> bool {
        crate::recovery::question_pending(self.prompt_owner(), cx)
            || self.clips_modal.active()
            || matches!(&self.playback,super::Playback::Project(project) if project.read(cx).prompt_active())
    }

    // Do not remove the native owner of a pending draft decision. A reply
    // must settle against the same project and source window that asked.
    pub(super) fn settle_frame_change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        !self.frame_prompt_active(cx)
            && !self.project_has_modal(window, cx)
            && !self.library_composing(cx)
            && self.settle_timeline_edits(window, cx)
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
        self.open_frame(serial, options, cx);
    }

    fn open_frame(&self, serial: u64, options: WindowOptions, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let main = self.main_window;
        #[cfg(all(feature = "visual-audit", target_os = "macos"))]
        let options = super::visual_audit::offscreen_options(options, cx);
        let requested_size = options.window_bounds.map(|bounds| bounds.get_bounds().size);
        let title = options.titlebar.as_ref().and_then(|bar| bar.title.clone());
        let open = gpui_kit::open_window(options, cx, move |window, cx| {
            if let Some(title) = title {
                crate::window_frame::set_title(window, cx, &title);
            }
            cx.new(|cx| Frame::new(owner, main, requested_size, window, cx))
        });
        cx.spawn(async move |owner, cx| {
            let result = open.await;
            cx.update(move |cx| match result {
                Ok((handle, frame)) => {
                    let content = frame.entity_id();
                    let transferred = with_main(&owner, main, cx, |this, window, cx| {
                        let restored = if let Some(layout) = this.frames.restoring.remove(&serial) {
                            this.complete_restore(layout, handle, frame, window, cx)
                        } else {
                            this.complete_float(serial, handle, frame, window, cx)
                        };
                        this.schedule_layout(cx);
                        restored
                    })
                    .unwrap_or(false);
                    if !transferred {
                        remove_frame(handle, content, cx);
                    }
                }
                Err(error) => {
                    with_main(&owner, main, cx, |this, window, cx| {
                        if let Some(layout) = this.frames.restoring.remove(&serial) {
                            eprintln!("Could not restore a floating Blue window: {error}");
                            this.recover_restored_tabs(layout.origins, window, cx);
                        } else if this.frames.pending.remove(&serial).is_some() {
                            super::files::alert(
                                &format!("Could not open the floating window: {error}"),
                                window,
                                cx,
                            );
                        }
                        this.schedule_layout(cx);
                    });
                }
            });
        })
        .detach();
    }

    pub(super) fn restore_frame(
        &mut self,
        layout: FrameLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.window_handle() != self.main_window {
            return;
        }
        let Some(title) = self.restore_title(&layout, cx) else {
            self.recover_restored_tabs(layout.origins, window, cx);
            self.schedule_layout(cx);
            return;
        };
        let (bounds, display_id) =
            bounds::restore(layout.bounds, layout.display.as_deref(), layout.inset, cx);
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            focus: false,
            ..Default::default()
        };
        let serial = self.frames.next_request;
        self.frames.next_request += 1;
        self.frames.restoring.insert(serial, layout);
        self.open_frame(serial, options, cx);
    }

    fn restore_title(&self, layout: &FrameLayout, cx: &App) -> Option<&'static str> {
        let keys = layout.tree.keys()?;
        if keys.len() != layout.origins.len()
            || keys.is_empty()
            || layout
                .origins
                .iter()
                .any(|(id, _)| !self.restore_unclaimed(*id, cx))
        {
            return None;
        }
        let panes = self.named_panes(cx);
        for key in &keys {
            let pane = panes.get(key)?;
            if !pane.read(cx).key.closable()
                || !layout
                    .origins
                    .iter()
                    .any(|(id, _)| *id == PanelId::from(pane.entity_id()))
            {
                return None;
            }
        }
        Some(panes.get(layout.tree.active_key()?)?.read(cx).title)
    }

    fn restore_unclaimed(&self, id: PanelId, cx: &App) -> bool {
        !self.frames.restoring(id)
            && self.frames.host(id).is_none()
            && locate(self.area.read(cx), id).is_none()
            && !self
                .rail_origins(cx)
                .into_iter()
                .any(|(panel, _)| panel == id)
    }

    fn complete_restore(
        &mut self,
        layout: FrameLayout,
        handle: AnyWindowHandle,
        frame: Entity<Frame>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use gpui_kit::component::ActiveTheme;
        let scale = crate::style::scale(cx.theme().font_size);
        let tree = self
            .restore_title(&layout, cx)
            .and_then(|_| layout.tree.build(&self.named_panes(cx), scale, cx));
        let area = frame.read(cx).area.clone();
        let focus = frame.read(cx).focus.clone();
        let content = frame.entity_id();
        let attached = tree.is_some_and(|tree| {
            handle
                .update(cx, |_, child, cx| {
                    if crate::window_content_id(child, cx) != Some(content) {
                        return false;
                    }
                    area.update(cx, |area, cx| area.set_center(tree, child, cx));
                    child.focus(&focus, cx);
                    true
                })
                .unwrap_or(false)
        });
        if attached {
            self.register_frame(handle, &frame, layout.origins, cx);
        } else {
            self.recover_restored_tabs(layout.origins, window, cx);
        }
        attached
    }

    fn recover_restored_tabs(
        &mut self,
        mut origins: Vec<(PanelId, Origin)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        origins.sort_by_key(|(_, origin)| origin.slot.index);
        let tabs: Vec<_> = origins
            .into_iter()
            .filter_map(|(id, origin)| {
                let pane = self
                    .restore_unclaimed(id, cx)
                    .then(|| self.pane_by_id(id))??;
                Some((pane, origin))
            })
            .collect();
        if !tabs.is_empty() {
            self.report_recovered_frame(window, cx);
        }
        self.area.update(cx, |area, cx| {
            for (pane, origin) in &tabs {
                origin.restore(pane, area, window, cx);
            }
            for (pane, origin) in &tabs {
                if let (Some(restored), Some(active)) = (
                    locate(area, pane.entity_id().into()),
                    locate(area, origin.active),
                ) && restored.node == active.node
                {
                    area.select_panel(origin.active, window, cx);
                }
            }
        });
        self.clean_docks(window, cx);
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
            || self.library_composing(cx)
            || self.arrangement_editing(cx)
            || self.project_code_composing(cx)
            || self.performance_dirty(cx)
            || self.timeline_renaming(cx)
            || self.property_draft(cx)
            || self.score_editor_draft(cx)
            || self.opcode_draft(cx)
            || self
                .project_properties
                .as_ref()
                .is_some_and(|form| form.read(cx).draft_id().is_some())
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
        self.register_frame(handle, &frame, request.origins, cx);
        self.clean_docks(window, cx);
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            if owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).frames.contains_window(handle))
            {
                let _ = handle.update(cx, |_, window, cx| {
                    if crate::window_content_id(window, cx) == Some(content) {
                        let _ = owner.update(cx, |owner, cx| {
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

    fn register_frame(
        &mut self,
        handle: AnyWindowHandle,
        frame: &Entity<Frame>,
        origins: Vec<(PanelId, Origin)>,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let main = self.main_window;
        let closed = cx.on_window_closed(move |cx, id| {
            if id != handle.window_id() {
                return;
            }
            let owner = owner.clone();
            cx.defer(move |cx| {
                with_main(&owner, main, cx, |this, _, cx| {
                    if let Some(index) = this.frames.index(handle) {
                        let frame = this.frames.live.remove(index);
                        this.frames.remember_closed(frame.origins);
                        this.frames_changed(cx);
                        cx.notify();
                    }
                });
            });
        });
        self.frames
            .closed
            .retain(|(id, _)| !origins.iter().any(|(panel, _)| panel == id));
        self.frames.live.push(Hosted {
            handle,
            content: frame.entity_id(),
            area: frame.read(cx).area.clone(),
            view: frame.downgrade(),
            origins,
            _closed: closed,
        });
        frame.update(cx, |_, cx| cx.notify());
        self.frames_changed(cx);
        cx.notify();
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
        self.reset_media_tools(cx);
        self.frames.pending.clear();
        self.frames.restoring.clear();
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

pub(super) fn remove_frame(handle: AnyWindowHandle, content: EntityId, cx: &mut App) {
    let _ = handle.update(cx, |_, window, cx| {
        if crate::window_content_id(window, cx) == Some(content) {
            window.remove_window();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{FrameLayout, Node, Origin, locate};
    use crate::{
        test_support::{TARGETS, open_score},
        workbench::locations::selected,
    };
    use gpui_kit::{
        self as gpui, TestAppContext, VisualTestContext, component::dock::DockPlacement, px, size,
    };

    #[gpui::test]
    fn restored_frame_failure_notifies_only_for_actual_panel_recovery(cx: &mut TestAppContext) {
        use gpui::component::WindowExt;
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let recover = |view: &mut VisualTestContext, detached: bool| {
            view.update(|window, cx| {
                shell.update(cx, |shell, cx| {
                    let output = shell.output;
                    let pane = shell.pane_by_id(output).unwrap();
                    let origin = Origin::capture(shell.area.read(cx), output).unwrap();
                    if detached {
                        shell
                            .area
                            .update(cx, |area, cx| area.remove_panel(pane, window, cx));
                    }
                    shell.recover_restored_tabs(vec![(output, origin)], window, cx);
                    assert!(locate(shell.area.read(cx), output).is_some());
                })
            });
            view.run_until_parked();
        };
        recover(&mut view, false);
        assert!(view.debug_bounds("frame-restore-warning").is_none());
        recover(&mut view, true);
        recover(&mut view, true);
        crate::workbench::preferences::tests::assert_warning_at_max_zoom(
            &mut view,
            "frame-restore-warning",
        );
        view.update(|window, cx| {
            assert_eq!(window.notifications(cx).len(), 1);
            assert!(!window.has_active_prompt());
        });
    }

    #[gpui::test]
    fn restored_frame_clamps_bounds_and_keeps_project_focus(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let main = view.update(|window, _| {
            window.activate_window();
            window.window_handle()
        });
        view.run_until_parked();
        let tree = view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let output = this.output;
                let pane = this.pane_by_id(output).unwrap();
                let origin = Origin::capture(this.area.read(cx), output).unwrap();
                let tree = Node::Tabs {
                    panels: vec![pane.read(cx).key.name().into()],
                    active: 0,
                };
                this.area
                    .update(cx, |area, cx| area.remove_panel(pane, window, cx));
                this.restore_frame(
                    FrameLayout {
                        bounds: [100_000., -100_000., 520., 240.],
                        display: None,
                        inset: [0.; 2],
                        tree: tree.clone(),
                        origins: vec![(output, origin)],
                    },
                    window,
                    cx,
                );
                assert!(this.frames.restoring(output));
                assert!(this.frames.layouts(1., cx).is_none());
                tree
            })
        });
        view.run_until_parked();
        let frame = view.update(|_, cx| {
            let workbench = shell.read(cx);
            assert_eq!(cx.active_window(), Some(main));
            assert!(!workbench.frames.pending());
            assert!(locate(workbench.area.read(cx), workbench.output).is_none());
            let saved = workbench.frames.layouts(1., cx).unwrap();
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].tree, tree);
            let [x, y, width, height] = saved[0].bounds;
            assert!(cx.displays().iter().any(|display| {
                let area = display.visible_bounds();
                px(x) >= area.left()
                    && px(y) >= area.top()
                    && px(x + width) <= area.right()
                    && px(y + height) <= area.bottom()
            }));
            workbench.frames.host(workbench.output).unwrap().0
        });
        let mut frame = VisualTestContext::from_window(frame, cx);
        frame.update(|window, cx| {
            assert!(window.focused(cx).is_some());
            assert!(window.is_action_available(&crate::CloseWindow, cx));
            assert!(window.is_action_available(&crate::ResetLayout, cx));
            assert!(
                window.is_action_available(
                    &*crate::workbench::registry::PanelKey::Score.action(),
                    cx
                )
            );
        });
        frame.simulate_resize(size(px(440.), px(260.)));
        view.run_until_parked();
        view.update(|_, cx| {
            assert_eq!(
                &shell.read(cx).frames.layouts(1., cx).unwrap()[0].bounds[2..],
                &[440., 260.]
            )
        });
        frame.update(|window, _| window.activate_window());
        frame.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-w"
        } else {
            "ctrl-w"
        });
        view.run_until_parked();
        view.update(|_, cx| assert_eq!(cx.windows().len(), 1));
    }

    #[gpui::test]
    fn reset_cancels_a_pending_frame_before_it_detaches_its_source(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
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
        crate::test_support::open_editor_and_output(&mut view);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        let (editor, details, output) = view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                let editor = this
                    .pane_for(PanelKey::ScoreEditor, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                let details = this
                    .pane_for(PanelKey::Properties, cx)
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
