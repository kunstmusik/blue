//! A preference records stable panel names, never handles or project content.
//! Validate and build the complete plan before replacing a single Kit region.
mod origin;
pub(super) mod storage;
#[cfg(test)]
pub(super) mod tests;
pub(super) mod tree;

use super::{
    Pane, Playback, Workbench,
    frames::FrameLayout,
    locations::{self, Slot},
    origin::Origin,
    registry::PanelKey,
};
use gpui_kit::{
    component::{ActiveTheme, dock::*},
    *,
};
use origin::{Catalog, Return};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tree::Node;

const VERSION: u8 = 1;
// Stable names written by version 1 before these panels were removed.
const GENERATED: &str = "GeneratedCsd";
const RETIRED_PANELS: &[&str] = &["ProjectDetails", "Syntax", GENERATED];
const REGIONS: [DockPlacement; 4] = [
    DockPlacement::Center,
    DockPlacement::Left,
    DockPlacement::Right,
    DockPlacement::Bottom,
];

fn retired_panel(name: &str) -> bool {
    RETIRED_PANELS.contains(&name)
}

#[derive(Default)]
pub(super) struct Preferences {
    ready: bool,
    scheduled: bool,
    revision: u64,
    reset_rev: u64,
    restoring: bool,
    frame_warning: bool,
    reveal: std::cell::Cell<Option<PanelId>>,
    focus: std::cell::Cell<Option<PanelId>>,
    pub(super) focus_file: Option<std::path::PathBuf>,
    last: Option<Layout>,
    preview_sizes: Vec<PreviewSize>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u8,
    layout: Option<Layout>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    regions: [Region; 4],
    rails: Vec<Return>,
    closed: Vec<Return>,
    windows: Vec<Detached>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    score_header_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    preview_sizes: Vec<PreviewSize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewSize {
    panel: String,
    edge: DockPlacement,
    extent: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Region {
    edge: DockPlacement,
    tree: Option<Node>,
    open: bool,
    extent: Option<f32>,
    manual: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Detached {
    bounds: [f32; 4],
    inset: [f32; 2],
    display: Option<String>,
    tree: Node,
    origins: Vec<Return>,
}

type Parked = Vec<(PanelId, Origin)>;
struct PreparedDock {
    edge: DockPlacement,
    layout: Option<DockLayout>,
    open: bool,
    size: Option<f32>,
    manual: bool,
}
struct Plan {
    docks: Vec<PreparedDock>,
    rails: Parked,
    closed: Parked,
    windows: Vec<FrameLayout>,
    preview_sizes: Vec<PreviewSize>,
}

fn scale(cx: &App) -> f32 {
    crate::style::scale(cx.theme().font_size)
}

impl Layout {
    fn contains_panel(&self, name: &str) -> bool {
        self.regions
            .iter()
            .filter_map(|region| region.tree.as_ref())
            .chain(self.windows.iter().map(|frame| &frame.tree))
            .any(|tree| tree.contains_panel(name))
            || self
                .rails
                .iter()
                .chain(&self.closed)
                .any(|origin| origin.panel == name)
    }

    fn prepare_restore(self, shell: &Workbench, cx: &App) -> Option<(Self, Plan)> {
        let legacy_preview =
            shell.layout_profile(cx) == "preview" && self.contains_panel(GENERATED);
        let mut layout = self.without_retired_panels().ok()?;
        if legacy_preview {
            let properties = PanelKey::ProjectProperties.name();
            // Reopen parked Properties only when the preview center is empty.
            // Validate saved origins before dropping one. Never move a live tab.
            if layout.regions[0].tree.is_none()
                && layout
                    .rails
                    .iter()
                    .chain(&layout.closed)
                    .any(|item| item.panel == properties)
            {
                layout.prepare(shell, cx)?;
                layout.rails.retain(|item| item.panel != properties);
                layout.closed.retain(|item| item.panel != properties);
            }
            // A collapsed dock still owns its tabs. Reopen it in place if
            // pruning the preview left no visible workspace.
            if layout.windows.is_empty()
                && !layout.regions.iter().any(|r| r.open && r.tree.is_some())
                && let Some(region) = layout.regions[1..].iter_mut().find(|region| {
                    region
                        .tree
                        .as_ref()
                        .is_some_and(|tree| tree.contains_panel(properties))
                })
            {
                region.open = true;
            }
            // The earliest previews had Generated CSD but no Project Properties.
            if !layout.contains_panel(properties) {
                let center = layout.regions[0].tree.get_or_insert_with(|| Node::Tabs {
                    panels: Vec::new(),
                    active: 0,
                });
                center.append_tab(properties).ok()?;
            }
        }
        let plan = layout.prepare(shell, cx)?;
        Some((layout, plan))
    }

    fn without_retired_panels(mut self) -> Result<Self, ()> {
        for region in &mut self.regions {
            if let Some(tree) = region.tree.take() {
                region.tree = tree.without_retired_panels()?;
                if region.tree.is_none() && region.edge != DockPlacement::Center {
                    region.open = false;
                }
            }
        }
        self.preview_sizes
            .retain(|size| !retired_panel(&size.panel));
        Return::remove_retired_panels(&mut self.rails);
        Return::remove_retired_panels(&mut self.closed);

        let mut windows = Vec::with_capacity(self.windows.len());
        for mut frame in self.windows {
            if let Some(tree) = frame.tree.without_retired_panels()? {
                frame.tree = tree;
                Return::remove_retired_panels(&mut frame.origins);
                windows.push(frame);
            }
        }
        self.windows = windows;
        Ok(self)
    }

    fn capture(shell: &Workbench, cx: &App) -> Option<Self> {
        let scale = scale(cx);
        let names = Catalog::new(shell, cx);
        let area = shell.area.read(cx);
        let state = area.dump(cx);
        let regions = REGIONS.map(|edge| {
            let extent = shell
                .extents
                .iter()
                .find(|e| e.placement == edge)
                .map(|e| f32::from(e.desired) / e.resized_at.unwrap_or(1.));
            Region {
                edge,
                tree: Node::capture_region(&state, edge, scale),
                extent,
                manual: shell
                    .extents
                    .iter()
                    .any(|e| e.placement == edge && e.resized_at.is_some()),
                open: edge == DockPlacement::Center || area.is_dock_open(edge),
            }
        });
        // A snapshot between Kit mutations may lack a measured subtree.
        // Do not publish those live tabs as closed.
        if regions.iter().any(|r| {
            r.tree.is_none()
                && area
                    .layout(r.edge)
                    .is_some_and(|t| t.panels().next().is_some())
        }) {
            return None;
        }
        let rails = names.save(&shell.rail_origins(cx), scale)?;
        let mut windows = Vec::new();
        for frame in shell.frames.layouts(scale, cx)? {
            windows.push(Detached {
                bounds: frame.bounds,
                display: frame.display,
                inset: frame.inset,
                tree: frame.tree,
                origins: names.save(&frame.origins, scale)?,
            });
        }
        let mut closed = Vec::new();
        for pane in shell.panes() {
            let id = pane.entity_id().into();
            if locations::locate(area, id).is_none()
                && shell.frames.host(id).is_none()
                && !rails.iter().any(|o| o.panel == pane.read(cx).key.name())
                && let Some(origin) = shell
                    .frames
                    .closed_origin(id)
                    .or_else(|| shell.locations.origin(id))
            {
                closed.push((id, origin));
            }
        }
        Some(Self {
            regions,
            rails,
            closed: names.save(&closed, scale)?,
            windows,
            score_header_width: None,
            preview_sizes: shell.preferences.preview_sizes.clone(),
        })
    }

    fn prepare(&self, shell: &Workbench, cx: &App) -> Option<Plan> {
        let panes = shell.named_panes(cx);
        let mut names = Catalog::new(shell, cx);
        let mut seen = HashSet::new();
        let scale = scale(cx);
        let mut docks = Vec::new();
        for (region, edge) in self.regions.iter().zip(REGIONS) {
            let center = edge == DockPlacement::Center;
            if region.edge != edge
                || center != region.extent.is_none()
                || (center && (!region.open || region.manual))
                || region
                    .extent
                    .is_some_and(|size| !(1.0..=65536.).contains(&size))
            {
                return None;
            }
            let layout = if let Some(tree) = &region.tree {
                for key in tree.keys()? {
                    if !seen.insert(key) {
                        return None;
                    }
                }
                Some(tree.build(&panes, scale, cx)?)
            } else {
                None
            };
            docks.push(PreparedDock {
                edge,
                layout,
                open: region.open,
                size: region.extent,
                manual: region.manual,
            });
        }
        // Source is the standalone document. Closing, hiding in a rail or
        // floating it would bypass the document window's close policy.
        if panes.contains_key(PanelKey::Source.name()) && !seen.contains(PanelKey::Source.name()) {
            return None;
        }
        if self.rails.iter().any(|r| r.edge == DockPlacement::Center) {
            return None;
        }
        let rails = names.load(&self.rails, scale, &mut seen)?;
        let closed = names.load(&self.closed, scale, &mut seen)?;
        let mut windows = Vec::new();
        for frame in &self.windows {
            let keys = frame.tree.keys()?;
            let [x, y, w, h] = frame.bounds;
            if ![x, y, w, h].iter().all(|f| f.is_finite())
                || !(1.0..=65536.).contains(&w)
                || !(1.0..=65536.).contains(&h)
                || !frame.inset.iter().all(|v| (-1.0..=512.).contains(v))
                || frame.display.as_ref().is_some_and(|s| s.len() > 128)
                || keys.len() != frame.origins.len()
                || !frame.origins.iter().all(|o| keys.contains(&o.panel))
            {
                return None;
            }
            frame.tree.build(&panes, scale, cx)?;
            let origins = names.load(&frame.origins, scale, &mut seen)?;
            windows.push(FrameLayout {
                bounds: frame.bounds,
                display: frame.display.clone(),
                inset: frame.inset,
                tree: frame.tree.clone(),
                origins,
            });
        }
        // Optional never-opened panels deliberately have no saved origin.
        if panes
            .iter()
            .any(|(name, pane)| pane.read(cx).key.initial() && !seen.contains(name))
            || seen.len() != panes.keys().filter(|key| seen.contains(*key)).count()
        {
            return None;
        }
        if self
            .score_header_width
            .is_some_and(|width| !(1.0..=65536.).contains(&width))
        {
            return None;
        }
        let mut targets = HashSet::new();
        if self.preview_sizes.iter().any(|size| {
            !panes.contains_key(&size.panel)
                || size.edge == DockPlacement::Center
                || !(1.0..=65536.).contains(&size.extent)
                || !targets.insert((&size.panel, size.edge))
        }) {
            return None;
        }
        Some(Plan {
            preview_sizes: self.preview_sizes.clone(),
            docks,
            rails,
            closed,
            windows,
        })
    }
}

impl Workbench {
    pub(super) fn preview_size(&self, key: PanelKey, edge: DockPlacement) -> Option<f32> {
        self.preferences
            .preview_sizes
            .iter()
            .find(|size| size.panel == key.name() && size.edge == edge)
            .map(|size| size.extent)
    }

    pub(super) fn save_preview_size(
        &mut self,
        key: PanelKey,
        edge: DockPlacement,
        extent: f32,
        cx: &mut Context<Self>,
    ) {
        let sizes = &mut self.preferences.preview_sizes;
        if let Some(size) = sizes
            .iter_mut()
            .find(|size| size.panel == key.name() && size.edge == edge)
        {
            size.extent = extent;
        } else {
            sizes.push(PreviewSize {
                panel: key.name().into(),
                edge,
                extent,
            });
        }
        self.schedule_layout(cx);
    }

    pub(super) fn named_panes(&self, cx: &App) -> HashMap<String, Entity<Pane>> {
        self.panes()
            .map(|pane| (pane.read(cx).key.name().to_owned(), pane.clone()))
            .collect()
    }

    fn layout_profile(&self, cx: &App) -> &'static str {
        match &self.playback {
            Playback::Project(p) if p.read(cx).history().is_some() => "project",
            Playback::Project(_) => "preview",
            _ => "source",
        }
    }

    pub(super) fn restore_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.reset_rev = crate::window_layout::reset_revision(cx);
        if !storage::enabled(cx) {
            return;
        }
        let profile = self.layout_profile(cx);
        self.preferences.revision = storage::revision(cx, profile);
        if let Some(bytes) = storage::load(cx, profile) {
            match serde_json::from_slice::<Envelope>(&bytes) {
                Ok(Envelope {
                    version: VERSION,
                    layout: Some(layout),
                }) => {
                    if let Some((layout, plan)) = layout.prepare_restore(self, cx) {
                        self.preferences.restoring = true;
                        self.apply_layout(plan, window, cx);
                        self.preferences.last = Some(layout);
                    } else if let Some(restore) = storage::restore_state(cx, profile) {
                        restore.reject();
                    }
                }
                Ok(Envelope {
                    version: VERSION,
                    layout: None,
                }) => {}
                _ => {
                    if let Some(restore) = storage::restore_state(cx, profile) {
                        restore.reject();
                    }
                }
            }
        }
        // Construction precedes installation of the Kit root. Only the current
        // owner may consume a notice shared across windows of the same profile.
        cx.defer_in(window, move |_, window, cx| {
            if !Self::owns_window(window, cx) {
                return;
            }
            let panels = storage::restore_state(cx, profile).is_some_and(|s| s.take_warning());
            let windows = crate::window_layout::storage::take_restore_warning(cx);
            if panels || windows {
                let revision = crate::window_layout::reset_revision(cx);
                restore_notice::<LayoutRestoreWarning>(
                    "layout-restore-warning",
                    move |cx| {
                        // Another profile's reset releases the shared window file,
                        // but cannot release this profile's panel file.
                        let affected = match (
                            panels,
                            windows && crate::window_layout::reset_revision(cx) == revision,
                        ) {
                            (true, true) => format!("{profile} panels and window positions"),
                            (true, false) => format!("{profile} panels"),
                            (false, _) => "window positions and splits".into(),
                        };
                        format!("Couldn’t load {affected}. Layout won’t save.")
                    },
                    "Use Window → Reset Windows.",
                    window,
                    cx,
                );
            }
        });
        if let Some(width) =
            crate::window_layout::split(crate::window_layout::SplitKey::ScoreMain, cx)
            && let Some(timeline) = &self.timeline
        {
            timeline.update(cx, |timeline, cx| timeline.set_split_width(width, cx));
        }
        if self.preferences.last.is_none() {
            self.preferences.last = Layout::capture(self, cx);
        }
        self.preferences.ready = true;
        self.schedule_layout(cx);
    }

    pub(super) fn report_recovered_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.preferences.frame_warning, true) {
            return;
        }
        cx.defer_in(window, |_, window, cx| {
            if Self::owns_window(window, cx) {
                let message = "Couldn’t reopen a window. Its panels are docked here.";
                restore_notice::<FrameRestoreWarning>(
                    "frame-restore-warning",
                    move |_| message.into(),
                    "Right-click a tab and choose Float.",
                    window,
                    cx,
                );
            }
        });
    }

    fn apply_layout(&mut self, mut plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_rails(cx);
        self.preferences.preview_sizes = plan.preview_sizes;
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for PreparedDock {
                edge,
                layout,
                open,
                size,
                manual,
            } in plan.docks
            {
                if let Some(size) = size
                    && let Some(extent) = self.extents.iter_mut().find(|e| e.placement == edge)
                {
                    extent.desired = px(size);
                    // Desired sizes were normalized to 100% on capture.
                    // Manual extents may exceed the responsive default cap.
                    extent.resized_at = manual.then_some(1.);
                    extent.applied = None;
                }
                if let Some(layout) = layout {
                    area.set_dock(edge, layout, window, cx);
                    if edge != DockPlacement::Center && area.is_dock_open(edge) != open {
                        area.toggle_dock(edge, window, cx);
                    }
                } else if edge == DockPlacement::Center {
                    area.set_center(DockLayout::tabs(), window, cx);
                } else {
                    area.remove_dock(edge, window, cx);
                }
            }
        });
        self.reset_locations(cx);
        // A surviving peer is authoritative even after Kit recreates its IDs.
        for (_, origin) in plan
            .rails
            .iter_mut()
            .chain(plan.closed.iter_mut())
            .chain(plan.windows.iter_mut().flat_map(|f| f.origins.iter_mut()))
        {
            if let Some(slot) = origin.peers.iter().find_map(|p| {
                locations::locate(self.area.read(cx), *p)
                    .filter(|s| s.placement == origin.slot.placement)
            }) {
                origin.slot.node = slot.node;
            }
        }
        self.frames.remember_closed(plan.closed);
        self.rails.update(cx, |rails, cx| {
            rails.restore_tabs(plan.rails);
            cx.notify();
        });
        self.sync_collapsed_docks(cx);
        self.geometry = None;
        self.reflow(window, cx);
        if let Some(id) = self
            .area
            .read(cx)
            .layout(DockPlacement::Center)
            .and_then(|tree| {
                tree.panels()
                    .find(|p| locations::selected(self.area.read(cx), *p))
            })
        {
            self.focus_panel(id, window, cx);
        } else {
            window.focus(&self.focus, cx);
        }
        for frame in plan.windows {
            self.restore_frame(frame, window, cx);
        }
        cx.notify();
    }

    // A Window command can arrive before a restored child has a Kit root.
    // Remember the most recent focus request independently of diagnostics.
    pub(super) fn queue_reveal(&self, id: PanelId, focus: bool) -> bool {
        let pending = if focus {
            &self.preferences.focus
        } else {
            &self.preferences.reveal
        };
        if self.frames.restoring(id) {
            pending.set(Some(id));
            return true;
        }
        pending.set(None);
        false
    }

    fn finish_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.preferences.reveal.take() {
            self.show_panel(id, window, cx);
        }
        if let Some(id) = self.preferences.focus.take()
            && let Some(pane) = self.pane_by_id(id)
        {
            let file = self.preferences.focus_file.take();
            self.activate_panel_with_file(pane.read(cx).key, file, window, cx);
        }
    }

    // Defer until Kit finishes its reconciliation. Multiple notifications in
    // one turn publish a single snapshot. A retiring root cannot write state.
    pub(super) fn schedule_layout(&mut self, cx: &mut Context<Self>) {
        if !self.preferences.ready || self.preferences.scheduled || self.frames.pending() {
            return;
        }
        self.preferences.scheduled = true;
        let main = self.main_window;
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            _ = main.update(cx, |_, window, cx| {
                _ = owner.update(cx, |shell, cx| {
                    shell.preferences.scheduled = false;
                    if !Self::owns_window(window, cx) || shell.frames.pending() {
                        return;
                    }
                    // Reopening on a different monitor can change sizes and
                    // child order. Establish this window's baseline without
                    // republishing it as a deliberate rearrangement.
                    if std::mem::take(&mut shell.preferences.restoring) {
                        shell.preferences.last = Layout::capture(shell, cx);
                    }
                    shell.finish_reveal(window, cx);
                    if let Some(layout) = Layout::capture(shell, cx)
                        && Some(&layout) != shell.preferences.last.as_ref()
                    {
                        let current = storage::revision(cx, shell.layout_profile(cx));
                        // A passive redraw from a different project (e.g.
                        // after app zoom) must not undo a newer reset.
                        if current != shell.preferences.revision
                            && !window.is_window_active()
                            && !cx
                                .active_window()
                                .is_some_and(|h| shell.frames.contains_window(h))
                        {
                            shell.preferences.last = Some(layout);
                        } else {
                            shell.publish_layout(Some(layout), cx);
                        }
                    }
                });
            });
        });
    }

    fn publish_layout(&mut self, layout: Option<Layout>, cx: &mut App) {
        let profile = self.layout_profile(cx);
        let envelope = Envelope {
            version: VERSION,
            layout,
        };
        if let Ok(bytes) = serde_json::to_vec(&envelope) {
            storage::save(cx, profile, bytes);
            self.preferences.revision = storage::revision(cx, profile);
            self.preferences.last = envelope.layout;
        }
    }

    pub(super) fn reset_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Clear window-layout.json, session editor bounds, and broadcast ResetRevision
        // to every open workbench, Settings, and editor window.
        let profile = self.layout_profile(cx);
        if let Some(restore) = storage::restore_state(cx, profile) {
            *restore = crate::layout_storage::Restore::Ready;
        }
        if self.preferences.ready {
            self.publish_layout(None, cx);
        } else {
            let envelope = Envelope {
                version: VERSION,
                layout: None,
            };
            if let Ok(bytes) = serde_json::to_vec(&envelope) {
                storage::save(cx, profile, bytes);
            }
        }
        crate::window_layout::reset_all(cx);
        self.apply_local_reset(window, cx);
        self.preferences.reset_rev = crate::window_layout::reset_revision(cx);
        self.preferences.revision = storage::revision(cx, profile);
    }

    pub(super) fn apply_external_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = crate::window_layout::reset_revision(cx);
        if current == self.preferences.reset_rev {
            return;
        }
        self.preferences.reset_rev = current;
        self.preferences.revision = storage::revision(cx, self.layout_profile(cx));
        self.apply_local_reset(window, cx);
    }

    fn apply_local_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::WindowExt;
        let profile = self.layout_profile(cx);
        if storage::restore_state(cx, profile)
            .is_none_or(|s| *s == crate::layout_storage::Restore::Ready)
        {
            window.remove_notification::<LayoutRestoreWarning>(cx);
        }
        window.remove_notification::<FrameRestoreWarning>(cx);
        self.preferences.restoring = false;
        self.preferences.reveal.set(None);
        self.preferences.focus.set(None);
        self.preferences.focus_file = None;
        self.preferences.preview_sizes.clear();
        self.reset_live_splitters(cx);
        self.layout(window, cx);
        if self.preferences.ready {
            self.preferences.last = Layout::capture(self, cx);
        }
        window.focus(&self.focus, cx);
    }

    fn reset_live_splitters(&mut self, cx: &mut Context<Self>) {
        if let Some(timeline) = &self.timeline {
            timeline.update(cx, |timeline, cx| timeline.reset_split_width(cx));
        }
        if let Some(orchestra) = &self.orchestra {
            orchestra.update(cx, |orchestra, cx| orchestra.reset_split(cx));
        }
        for (_, view) in self.track_editors.views() {
            view.update(cx, |orchestra, cx| orchestra.reset_split(cx));
        }
        if let Some(opcodes) = &self.opcodes {
            opcodes.update(cx, |opcodes, cx| opcodes.reset_split(cx));
        }
        if let Some(media) = &self.media_tools {
            media.reset_splits(cx);
        }
        self.effects.reset_splits(cx);
        if let Some(score_panel) = self.score_panel() {
            score_panel
                .pattern
                .update(cx, |pattern, cx| pattern.reset_splits(cx));
            score_panel
                .piano_roll
                .update(cx, |roll, cx| roll.reset_field_split(cx));
            score_panel
                .sound_object
                .update(cx, |editor, cx| editor.reset_line_splits(cx));
        }
    }
}

pub(crate) fn install(cx: &mut App) {
    storage::install(cx, crate::zoom::preferences::config_dir());
    if crate::window_layout::split(crate::window_layout::SplitKey::ScoreMain, cx).is_none()
        && let Some(bytes) = storage::load(cx, "project")
        && let Ok(Envelope {
            version: VERSION,
            layout: Some(layout),
        }) = serde_json::from_slice::<Envelope>(&bytes)
        && let Some(width) = layout.score_header_width
    {
        crate::window_layout::seed_score_main_from_legacy(width, cx);
    }
}

struct LayoutRestoreWarning;
struct FrameRestoreWarning;

fn restore_notice<T: 'static>(
    selector: &'static str,
    message: impl Fn(&App) -> String + 'static,
    instruction: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    use crate::style::{BlueTypography, TextRole};
    use gpui_kit::component::{
        WindowExt,
        notification::{Notification, NotificationType},
    };
    window.push_notification(
        Notification::new()
            .id::<T>()
            // Kit fixes the card width in pixels. Keep its gutters bounded
            // while the icon and text follow the full workspace zoom.
            .px(px(12.))
            .gap(px(8.))
            .with_type(NotificationType::Warning)
            .autohide(false)
            .content(move |_, _, cx| {
                div()
                    .debug_selector(|| selector.into())
                    .blue_text(TextRole::Body)
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w_full()
                    .child(crate::style::measured(SharedString::from(message(cx))))
                    .child(
                        div()
                            .debug_selector(|| "restore-instruction".into())
                            .child(crate::style::measured(SharedString::from(instruction))),
                    )
                    .into_any_element()
            }),
        cx,
    );
}
