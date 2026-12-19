mod clipboard;
mod inspector;
mod locations;
pub(crate) mod registry;
use registry::PanelKey;
pub(crate) mod pattern_editor;
pub(crate) mod piano_roll;
mod properties;
mod score_panel;
mod snap;
use inspector::{Inspector, PaneActivity};
use score_panel::ScorePanel;
pub(crate) mod files;
mod orchestra;
use crate::style::unit;
use orchestra::Orchestra;
mod timeline;
use timeline::{PickScore, SelectScores, Timeline};
pub(crate) mod transport;

use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::Player,
    panels::{Output, ScoreEditor, Syntax},
    project::{Command, ProjectDetails, ProjectEditor, Selection, Target, Unavailable},
};
use blue_data::project::ProjectOperation;
use gpui_kit::{
    component::{ActiveTheme, Theme, dock::*},
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

#[derive(Clone, Copy)]
enum PaneFocus {
    TrackContainer,
    LeaveUntracked,
}

struct Pane {
    key: PanelKey,
    title: &'static str,
    focus: FocusHandle,
    content: AnyView,
    focus_policy: PaneFocus,
}

impl EventEmitter<PanelEvent> for Pane {}
impl Focusable for Pane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for Pane {
    fn set_active(&mut self, active: bool, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneActivity(active));
    }

    fn panel_name(&self) -> &'static str {
        self.key.name()
    }
    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneActivity(false));
    }
    fn closable(&self, _: &App) -> bool {
        self.key.closable()
    }
}
impl Panel for Pane {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title
    }
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        Some(PanelControl::Toolbar)
    }
}
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .text_size(unit(13.))
            .when(
                matches!(self.focus_policy, PaneFocus::TrackContainer),
                |el| el.track_focus(&self.focus),
            )
            .child(self.content.clone())
    }
}

fn pane(
    key: PanelKey,
    view: impl Into<AnyView>,
    focus_policy: PaneFocus,
    cx: &mut App,
) -> Entity<Pane> {
    cx.new(|cx| Pane::new(key, view, focus_policy, cx))
}

impl Pane {
    fn new(
        key: PanelKey,
        view: impl Into<AnyView>,
        focus_policy: PaneFocus,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            key,
            title: key.title(),
            content: view.into(),
            focus: cx.focus_handle(),
            focus_policy,
        }
    }
}

enum Playback {
    SourceOnly(Entity<Source>),
    Editor(Entity<Source>, Option<PathBuf>),
    Project(Entity<ProjectEditor>),
}

// The kit stores absolute dock sizes. Keep the desired extent separate from
// its constrained projection, so a round trip never scales a rounded result.
struct DockExtent {
    placement: DockPlacement,
    desired: Pixels,
    resized_at: Option<f32>,
    applied: Option<Pixels>,
}

impl DockExtent {
    fn new(placement: DockPlacement, desired: f32) -> Self {
        Self {
            placement,
            desired: px(desired),
            resized_at: None,
            applied: None,
        }
    }
}

struct ProjectPanels {
    generated: Entity<Pane>,
    details: PanelId,
    inspector: Option<Inspector>,
    score_editor: Option<ScorePanel>,
}

pub struct Workbench {
    extents: [DockExtent; 2],
    geometry: Option<(Size<Pixels>, f32)>,
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    locations: locations::PanelLocations,
    timeline: Option<Entity<Timeline>>,
    project_panels: Option<ProjectPanels>,
    playback: Playback,
    player: Entity<Player>,
    output: PanelId,
    picking: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workbench {
    fn preview_range(&self, cx: &App) -> Option<blue_data::project::RenderRange> {
        self.timeline.as_ref()?.read(cx).preview_range(cx)
    }

    fn reveal_start(&self, cx: &mut App) {
        if let Some(timeline) = &self.timeline {
            timeline.update(cx, Timeline::reveal_start);
        }
    }

    pub fn new(input: Input, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (area, skin) = DockSkin::dock_area("blue", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        let mut center = vec![];
        let mut bottom = vec![];
        let mut right = vec![];
        let player = cx.new(|cx| {
            cx.on_app_quit(|this: &mut Player, cx| {
                this.stop();
                let jobs = this.generation.clone();
                cx.background_executor().spawn(async move {
                    // Wait for cancellation cleanup within GPUI's quit budget.
                    // The helper also watches its parent in case of abrupt exit.
                    drop(jobs.lock());
                })
            })
            .detach();
            Player::default()
        });
        let mut subscriptions = vec![cx.observe_in(&player, window, |this, player, window, cx| {
            if Self::owns_window(window, cx) {
                if player.read(cx).failed {
                    this.show_output(window, cx);
                }
                cx.notify();
            }
        })];
        // A close approved by a prompt can bypass the direct close command.
        // Cancel on actual removal even if another handle still owns the player.
        let window_id = window.window_handle().window_id();
        let closing_player = player.downgrade();
        subscriptions.push(cx.on_window_closed(move |cx, closed| {
            if closed == window_id {
                let _ = closing_player.update(cx, |player, _| player.stop());
            }
        }));
        let mut timeline = None;
        let mut project_panels = None;
        let playback = match input {
            Input::Project(preview) => {
                preview.identify(window);
                if preview.history().is_some()
                    && let Some(path) = preview.path()
                {
                    crate::recents::record(path, cx);
                }
                let preview = cx.new(|cx| {
                    let mut preview = *preview;
                    preview.reset_draft(window, cx);
                    preview
                });
                let mut timeline_pane = None;
                let mut score_editor = None;
                if let Some(history) = preview.read(cx).history() {
                    let groups = history.document().keyed_score_timeline();
                    let score =
                        cx.new(|cx| Timeline::new(preview.clone(), groups, player.clone(), cx));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        |this, _, event: &PickScore, window, cx| {
                            if !Self::owns_window(window, cx) {
                                return;
                            }
                            let Playback::Project(preview) = &this.playback else {
                                return;
                            };
                            preview.update(cx, |p, cx| {
                                p.request_switch(
                                    crate::project::Target::Score(event.0.clone()),
                                    window,
                                    cx,
                                )
                            });
                        },
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        |this, _, event: &SelectScores, window, cx| {
                            if Self::owns_window(window, cx)
                                && let Playback::Project(project) = &this.playback
                            {
                                project.update(cx, |p, cx| {
                                    p.request_switch(Target::Scores(event.0.clone()), window, cx)
                                });
                            }
                        },
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        |this, _, event: &timeline::InspectObject, window, cx| {
                            if Self::owns_window(window, cx)
                                && let Playback::Project(project) = &this.playback
                            {
                                project.update(cx, |p, cx| {
                                    p.request_switch(Target::Object(event.0.clone()), window, cx)
                                });
                            }
                        },
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        |this, score, event: &timeline::Navigate, window, cx| {
                            if Self::owns_window(window, cx)
                                && this.settle_timeline_edits(window, cx)
                                && let Playback::Project(project) = &this.playback
                                && project.update(cx, |p, cx| p.clear_for_navigation(window, cx))
                            {
                                score.update(cx, |s, cx| s.navigate(event.0.clone(), cx));
                            }
                        },
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        Self::score_clipboard_command,
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &score,
                        window,
                        |this, _, operation: &ProjectOperation, window, cx| {
                            this.project_command(operation.clone().into(), window, cx);
                        },
                    ));
                    subscriptions.push(cx.observe_in(&score, window, |this, _, window, cx| {
                        this.sync_native_menu(window, cx);
                        cx.notify();
                    }));
                    timeline = Some(score.clone());
                    let tab = pane(PanelKey::Score, score, PaneFocus::TrackContainer, cx);
                    timeline_pane = Some(tab.clone());
                    center.push(tab);
                    let orchestra = cx.new(|cx| Orchestra::new(preview.clone(), cx));
                    center.push(pane(
                        PanelKey::Orchestra,
                        orchestra,
                        PaneFocus::TrackContainer,
                        cx,
                    ));
                    score_editor = Some(ScorePanel::install(
                        &preview,
                        &area,
                        &mut bottom,
                        &mut subscriptions,
                        window,
                        cx,
                    ));
                    subscriptions.push(cx.subscribe_in(
                        &preview,
                        window,
                        Self::select_project_target,
                    ));
                }
                subscriptions.push(cx.observe_in(&preview, window, |this, _, window, cx| {
                    if Self::owns_window(window, cx) {
                        this.refresh_inspector(window, cx);
                        this.update_edited(window, cx);
                        this.sync_native_menu(window, cx);
                        cx.notify();
                    }
                }));
                let generated = cx.new(|cx| Self::project_pane(&preview, window, cx));
                let first = timeline_pane.as_ref().unwrap_or(&generated);
                window.focus(&Focusable::focus_handle(first, cx), cx);
                center.push(generated.clone());
                let details = cx.new(|cx| ProjectDetails::new(preview.clone(), cx));
                let details = pane(PanelKey::Details, details, PaneFocus::TrackContainer, cx);
                let details_id = details.entity_id().into();
                right.push(details);
                let inspector = score_editor
                    .is_some()
                    .then(|| Inspector::install(&mut right, &mut subscriptions, window, cx));
                project_panels = Some(ProjectPanels {
                    generated,
                    details: details_id,
                    score_editor,
                    inspector,
                });
                Playback::Project(preview)
            }
            Input::Editor {
                name,
                text,
                directory,
            } => {
                window.set_window_title(&format!("{name}  —  Blue"));
                let playable = std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("csd"));
                let source = cx.new(|cx| Source::new(name, text, window, cx));
                let focus = source.read(cx).editor.focus_handle(cx);
                window.focus(&focus, cx);
                center.push(cx.new(|_| Pane {
                    key: PanelKey::Source,
                    title: if playable { "CSD" } else { "Source" },
                    focus,
                    content: source.clone().into(),
                    focus_policy: PaneFocus::LeaveUntracked,
                }));
                let syntax = cx.new(|cx| {
                    cx.observe(&source, |_, _, cx| cx.notify()).detach();
                    Syntax(source.clone())
                });
                bottom.push(pane(
                    PanelKey::Syntax,
                    syntax,
                    PaneFocus::TrackContainer,
                    cx,
                ));
                if playable {
                    Playback::Editor(source, directory)
                } else {
                    Playback::SourceOnly(source)
                }
            }
        };
        let output = cx.new(|cx| Output::new(&player, cx));
        let output_pane = pane(PanelKey::Output, output, PaneFocus::TrackContainer, cx);
        let output = PanelId::from(output_pane.entity_id());
        bottom.push(output_pane);
        let groups = [
            (DockPlacement::Center, center),
            (DockPlacement::Right, right),
            (DockPlacement::Bottom, bottom),
        ];
        subscriptions.extend([
            cx.observe(&area, |this, _, cx| this.dock_changed(cx)),
            cx.subscribe(&area, |this, _, _: &DockEvent, cx| {
                this.dock_changed(cx);
            }),
            cx.observe_window_bounds(window, Self::geometry_changed),
            cx.observe_global_in::<Theme>(window, Self::geometry_changed),
            cx.on_focus_lost(window, |this, window, cx| {
                if Self::owns_window(window, cx) {
                    // The previous focus handle may still be alive inside a hidden dock.
                    window.focus(&this.focus, cx);
                    window.defer(cx, |window, _| window.refresh());
                }
            }),
        ]);
        if cfg!(any(target_os = "macos", test)) {
            subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
                this.sync_native_menu(window, cx);
            }));
            // The Kit root is installed after the workbench is constructed.
            cx.defer_in(window, |this, window, cx| this.sync_native_menu(window, cx));
        }
        let mut this = Self {
            extents: Self::default_extents(&playback, cx),
            geometry: None,
            area,
            groups,
            locations: Default::default(),
            timeline,
            project_panels,
            playback,
            player,
            output,
            picking: false,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |this, cx| {
                    !Self::owns_window(window, cx) || this.should_close(window, cx)
                })
                .unwrap_or(true)
        });
        this.layout(window, cx);
        this
    }

    fn owns_window(window: &Window, cx: &Context<Self>) -> bool {
        crate::window_content_id(window, cx) == Some(cx.entity_id())
    }

    fn geometry_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Self::owns_window(window, cx) {
            self.reflow(window, cx);
        }
    }

    fn playback_checks(&self, cx: &App) -> crate::menus::PlaybackChecks {
        crate::menus::PlaybackChecks {
            follow: self.follow(cx),
            looping: match &self.playback {
                Playback::Project(project) => project
                    .read(cx)
                    .transport()
                    .is_some_and(|t| t.patch.range.looping),
                _ => false,
            },
        }
    }

    fn sync_native_menu(&self, window: &Window, cx: &mut Context<Self>) {
        if cfg!(any(target_os = "macos", test))
            && window.is_window_active()
            && Self::owns_window(window, cx)
        {
            crate::menus::sync_native(self.playback_checks(cx), cx);
        }
    }

    // Keep each view alive across moves and resets, including its local undo stack.
    fn layout(&mut self, window: &mut Window, cx: &mut App) {
        // Replacing the dock tree doesn't send deactivation to the old tab.
        if let Some(panel) = self.score_panel() {
            panel.cancel_preview(cx);
        }
        if let Some(inspector) = self
            .project_panels
            .as_mut()
            .and_then(|p| p.inspector.as_mut())
        {
            inspector.active = false;
            self.refresh_inspector(window, cx);
        }
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for (placement, group) in &self.groups {
                if group.is_empty() {
                    area.remove_dock(*placement, window, cx);
                    continue;
                }
                let mut tabs = DockLayout::tabs();
                for pane in group.iter().filter(|pane| pane.read(cx).key.initial()) {
                    tabs = tabs.panel_view(panel_handle(pane.clone()), cx);
                }
                area.set_dock(*placement, tabs, window, cx);
            }
            for placement in [DockPlacement::Right, DockPlacement::Bottom] {
                if area.has_dock(placement) && !area.is_dock_open(placement) {
                    area.toggle_dock(placement, window, cx);
                }
            }
        });
        self.reset_locations(cx);
        self.extents = Self::default_extents(&self.playback, cx);
        self.geometry = None;
        self.reflow(window, cx);
    }

    fn default_extents(playback: &Playback, cx: &App) -> [DockExtent; 2] {
        [
            DockExtent::new(DockPlacement::Right, 310.),
            DockExtent::new(
                DockPlacement::Bottom,
                match playback {
                    Playback::Project(p) if p.read(cx).history().is_some() => 245.,
                    Playback::Project(_) => 175.,
                    _ => 275.,
                },
            ),
        ]
    }

    fn reflow(&mut self, window: &mut Window, cx: &mut App) {
        let viewport = window.viewport_size();
        // Kit applies the theme's rem size during frame preparation. A
        // theme notification can arrive before the window has drawn that frame.
        let rem = cx.theme().font_size;
        let scale = crate::style::scale(rem);
        let previous = self.geometry.replace((viewport, scale));
        if previous == self.geometry {
            return;
        }
        let old_scale = previous.map_or(scale, |(_, factor)| factor);
        self.area.update(cx, |area, cx| {
            let top =
                transport::Layout::for_viewport(viewport, rem).height_rem() + crate::menus::ROW_REM;
            let height = (viewport.height - rem * top).max(px(0.));
            // Kit's unscaled minimum is 100px. Reserve space for the editor
            // during edge drags too, without consuming a small viewport.
            let reserve = |available: Pixels| (px(100.) * scale).min(available * 0.5);
            // Keep a tab, a source line and its status strip visible when
            // an even split would squeeze out the editor. Kit still enforces
            // its fixed 100px lower bound on the bottom dock.
            let center_height = match self.playback {
                // Project score editors live in the bottom dock.
                Playback::Project(_) => reserve(height),
                _ => reserve(height).max((px(84.) * scale).min(height)),
            };
            area.set_center_min_size(size(reserve(viewport.width), center_height), cx);
            for extent in &mut self.extents {
                let placement = extent.placement;
                let Some(actual) = area.dock_size(placement) else {
                    continue;
                };
                if extent.applied.is_some_and(|last| last != actual) {
                    // A user resize since the last projection becomes the new baseline.
                    extent.desired = actual;
                    extent.resized_at = Some(old_scale);
                }
                let available = if placement == DockPlacement::Right {
                    viewport.width
                } else {
                    height
                };
                let limit = if placement == DockPlacement::Bottom {
                    height - center_height
                } else {
                    available - reserve(available)
                };
                // Default docks take at most half the viewport.
                // Preserve larger user drags and restore exact sizes at their original scale.
                let projected = match extent.resized_at {
                    Some(at) => extent.desired * (scale / at),
                    None => (extent.desired * scale).min(available * 0.5),
                };
                area.set_dock_size(placement, projected.min(limit), window, cx);
                extent.applied = area.dock_size(placement);
            }
        });
    }

    fn project_pane(preview: &Entity<ProjectEditor>, window: &mut Window, cx: &mut App) -> Pane {
        if let Some(csd) = preview.read(cx).csd() {
            let source = cx.new(|cx| Source::generated(&csd, window, cx));
            Pane {
                key: PanelKey::Generated,
                title: "Generated CSD",
                focus: source.read(cx).editor.focus_handle(cx),
                content: source.into(),
                focus_policy: PaneFocus::LeaveUntracked,
            }
        } else {
            let error = cx.new(|_| Unavailable(preview.clone()));
            Pane {
                key: PanelKey::Generated,
                title: if preview.read(cx).java_enabled() {
                    "Generated CSD"
                } else {
                    "Project error"
                },
                focus: cx.focus_handle(),
                content: error.into(),
                focus_policy: PaneFocus::TrackContainer,
            }
        }
    }

    fn select_project_target(
        &mut self,
        project: &Entity<ProjectEditor>,
        selection: &Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || !project.read(cx).selection_is_current(selection, cx) {
            return;
        }
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        if selection.apply {
            self.project_command(Command::Apply, window, cx);
            if project.read(cx).pending(cx) {
                return;
            }
        }
        if matches!(selection.target, Target::Score(_))
            && let Some(panels) = &self.project_panels
            && let Some(editor) = &panels.score_editor
        {
            if !panels.inspector.as_ref().is_some_and(|i| i.active) {
                self.show_panel(panels.details, window, cx);
            }
            self.show_panel(editor.id, window, cx);
        }
        project.update(cx, |p, cx| {
            p.accept_selection(&selection.target, window, cx)
        });
        if matches!(selection.target, Target::Object(_))
            && let Some(inspector) = self
                .project_panels
                .as_ref()
                .and_then(|p| p.inspector.as_ref())
        {
            self.show_panel(inspector.id, window, cx);
            if project.read(cx).has_object_editor()
                && let Some(editor) = self.score_panel()
            {
                self.show_panel(editor.id, window, cx);
            }
            if let Some(timeline) = self.timeline.as_ref() {
                window.focus(&timeline.read(cx).surface_focus(), cx);
            }
        }
    }

    // Take a snapshot outside Timeline's update so the document command can
    // complete synchronously before a pending save, history move or close.
    fn settle_timeline_edits(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.settle_editor_drafts(window, cx) {
            return false;
        }
        let Some(timeline) = self.timeline.clone() else {
            return true;
        };
        let edit = timeline
            .read(cx)
            .marker_rename_patch(cx)
            .map(ProjectOperation::Marker)
            .or_else(|| {
                timeline
                    .read(cx)
                    .layer_draft_patch(cx)
                    .map(ProjectOperation::Layer)
            });
        if let Some(edit) = edit
            && !self.run_project_command(edit.into(), window, cx)
        {
            return false;
        }
        timeline.update(cx, |t, cx| {
            t.finish_marker_rename(window, cx);
            t.finish_layer_activity(window, cx);
        });
        true
    }

    fn timeline_renaming(&self, cx: &App) -> bool {
        self.timeline.as_ref().is_some_and(|timeline| {
            let timeline = timeline.read(cx);
            timeline.marker_renaming() || timeline.layer_renaming()
        })
    }

    fn project_command(&mut self, cmd: Command<'_>, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_project_command(cmd, window, cx);
    }

    fn apply_project_command(
        &mut self,
        cmd: Command<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !Self::owns_window(window, cx) {
            return false;
        }
        let Playback::Project(preview) = &self.playback else {
            return false;
        };
        if !matches!(cmd, Command::Operation(..))
            && let Some(panel) = self.score_panel()
        {
            panel.cancel_preview(cx);
        }
        // Project Details and Orchestra have a separate buffer. Discard
        // remains available if that buffer has disabled the roll inputs.
        if matches!(cmd, Command::Discard)
            && preview.read(cx).pending(cx)
            && self.piano_property_draft(cx)
        {
            return self.run_project_command(cmd, window, cx);
        }
        // Publishing a score editor draft would drop the redo branch before we
        // could replay it. Leave both intact for an explicit choice.
        if matches!(cmd, Command::Redo) && self.score_editor_draft(cx) {
            return false;
        }
        // Publishing a property changes the revision. A previously prepared
        // gesture must then wait for a new press on the current geometry.
        if matches!(
            cmd,
            Command::Operation(
                ProjectOperation::PatternGrid(_) | ProjectOperation::PianoRoll(_),
                _
            )
        ) && self.timeline_renaming(cx)
        {
            self.settle_timeline_edits(window, cx);
            return false;
        }
        if matches!(cmd, Command::Operation(..))
            && (self.property_draft(cx) || self.score_editor_draft(cx))
        {
            self.settle_editor_drafts(window, cx);
            return false;
        }
        if matches!(cmd, Command::Save) {
            if self.picking {
                return false;
            }
            if preview.read(cx).path().is_none() {
                self.save_as(window, cx);
                return false;
            }
        }
        // Project history cancels a transient color or resize preview. A
        // newly committed preview here would discard the pending redo branch.
        if matches!(cmd, Command::Undo | Command::Redo)
            && let Some(timeline) = &self.timeline
            && !timeline.read(cx).layer_renaming()
        {
            timeline.update(cx, |t, cx| t.finish_layer_activity(window, cx));
        }
        if matches!(
            cmd,
            Command::Save
                | Command::SaveAs(_)
                | Command::Undo
                | Command::Redo
                | Command::Apply
                | Command::Discard
        ) && !self.settle_timeline_edits(window, cx)
        {
            return false;
        }
        self.run_project_command(cmd, window, cx)
    }

    fn run_project_command(
        &mut self,
        cmd: Command<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Playback::Project(preview) = &self.playback else {
            return false;
        };
        // The roll form owns validation feedback. Stale transport gestures
        // are ignored silently, as before.
        let alert_on_error = match &cmd {
            Command::Apply | Command::Save | Command::SaveAs(_) => true,
            Command::Operation(ProjectOperation::PianoRoll(_), _) => !self.piano_property_draft(cx),
            Command::Operation(operation, _) => {
                !matches!(operation, ProjectOperation::Transport(_))
            }
            _ => false,
        };
        let changed = preview.update(cx, |p, cx| {
            p.command(
                cmd,
                |cx| {
                    self.player.update(cx, |player, cx| {
                        // A stale failure must not reopen Output on the next edit.
                        if player.active() || player.elapsed().is_some() {
                            player.stop();
                            cx.notify();
                        }
                    });
                },
                window,
                cx,
            )
        });
        let success = preview.read(cx).message.is_empty();
        if alert_on_error && !success {
            let message = preview.read(cx).message.clone();
            files::alert(&message, window, cx);
        }
        if changed {
            // Coalesced observations may skip individual undo steps. Rebind
            // now so each row transition applies exactly once.
            if let Some(panel) = self.score_panel() {
                panel.sync_project(window, cx);
            }
            self.update_project_pane(window, cx);
        }
        cx.notify();
        success
    }

    fn update_project_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Playback::Project(preview), Some(panels)) = (&self.playback, &self.project_panels) {
            let tab = &panels.generated;
            let focused = Focusable::focus_handle(tab, cx).is_focused(window);
            tab.update(cx, |pane, cx| {
                *pane = Self::project_pane(preview, window, cx);
                cx.notify();
            });
            if focused {
                window.focus(&Focusable::focus_handle(tab, cx), cx);
            }
        }
        cx.notify();
    }

    fn finish_java(
        &self,
        token: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Player, &str, Option<&std::path::Path>, &mut Context<Player>),
    ) {
        if !Self::owns_window(window, cx) {
            self.player.update(cx, |player, cx| {
                if player.cancel_preparation(token) {
                    cx.notify();
                }
            });
            return;
        }
        let Playback::Project(preview) = &self.playback else {
            return;
        };
        let current = self.player.update(cx, |player, cx| {
            if !player.finish_preparation(token, &result) {
                return false;
            }
            if let Ok(csd) = &result {
                let dir = preview.read(cx).directory().map(PathBuf::from);
                start(player, csd, dir.as_deref(), cx);
            }
            cx.notify();
            true
        });
        if current {
            preview.update(cx, |p, cx| {
                p.generated(Some(&result));
                cx.notify();
            });
            self.update_project_pane(window, cx);
        }
    }

    fn can_toggle_playback(&self, cx: &App) -> bool {
        self.player.read(cx).active()
            || match &self.playback {
                Playback::SourceOnly(_) => false,
                Playback::Editor(..) => true,
                Playback::Project(preview) => {
                    let preview = preview.read(cx);
                    preview.csd().is_some() || preview.java_enabled()
                }
            }
    }

    fn toggle_csd(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Stopping a running or preparing performance must always work,
        // including while an inspector field is incomplete.
        if self.player.read(cx).active() {
            self.player.update(cx, |player, cx| {
                player.stop();
                cx.notify();
            });
            return;
        }
        if !self.settle_timeline_edits(window, cx) {
            return;
        }
        if let Playback::Project(preview) = &self.playback
            && let Some((config, document)) = preview.read(cx).java_snapshot()
        {
            preview.update(cx, |preview, cx| {
                preview.generated(None);
                cx.notify();
            });
            self.update_project_pane(window, cx);
            let token = self.player.update(cx, |player, cx| {
                cx.notify();
                player.prepare()
            });
            let options = blue_host::Options {
                java: Some(config),
                cancelled: token.clone(),
                ..Default::default()
            };
            let jobs = self.player.read(cx).generation.clone();
            let worker = cx.background_executor().spawn(async move {
                let _guard = jobs
                    .lock()
                    .map_err(|_| "Java worker interrupted".to_string())?;
                blue_host::compile(&document, false, &options)
            });
            let looping = preview
                .read(cx)
                .transport()
                .is_some_and(|t| t.patch.range.looping);
            cx.spawn_in(window, async move |shell, cx| {
                let result = worker.await;
                _ = shell.update_in(cx, |shell, window, cx| {
                    shell.finish_java(&token, result, window, cx, |player, csd, dir, cx| {
                        player.start_project(csd, dir, looping, cx)
                    });
                });
            })
            .detach();
            return;
        }
        self.player.update(cx, |player, cx| match &self.playback {
            Playback::SourceOnly(_) => {}
            Playback::Editor(source, dir) => {
                let text = source.read(cx).editor.read(cx).value();
                player.start(&text, dir.as_deref(), cx);
            }
            Playback::Project(preview) => {
                let preview = preview.read(cx);
                if let Some(csd) = preview.csd() {
                    let dir = preview.directory().map(PathBuf::from);
                    let looping = preview.transport().is_some_and(|t| t.patch.range.looping);
                    player.start_project(&csd, dir.as_deref(), looping, cx);
                }
            }
        });
    }

    fn show_output(&self, window: &mut Window, cx: &mut App) {
        self.show_panel(self.output, window, cx);
    }

    fn show_panel(&self, panel: PanelId, window: &mut Window, cx: &mut App) {
        let Some(pane) = self
            .panes()
            .find(|pane| PanelId::from(pane.entity_id()) == panel)
        else {
            return;
        };
        let placement = pane.read(cx).key.placement();
        self.area.update(cx, |area, cx| {
            self.locations.reveal(pane, placement, area, window, cx);
        });
        // Dock notifications can coalesce if another tab is selected and
        // restored before the next frame. Invalidate the hidden edit now.
        self.score_panel_layout_changed(cx);
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = match &self.playback {
            Playback::Project(project) => Some(project.read(cx)),
            _ => None,
        };
        let history = p.and_then(ProjectEditor::history);
        let pending = p.is_some_and(|p| p.pending(cx));
        let editable = history.is_some();
        let can_cue = p.is_some_and(|p| p.transport().is_some() && p.can_set_range(cx));
        let inline_edit =
            self.score_editor_draft(cx) || self.property_draft(cx) || self.timeline_renaming(cx);
        let can_undo =
            !pending && (inline_edit || history.is_some_and(|h| h.undo_label().is_some()));
        let can_redo = !pending
            && !self.score_editor_draft(cx)
            && history.is_some_and(|h| h.redo_label().is_some());
        let checks = self.playback_checks(cx);
        let area = self.area.read(cx);
        self.window_commands(div(), cx)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &crate::OpenProject, window, cx| {
                    this.open_project(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &crate::CloseWindow, window, cx| {
                this.close(window, cx);
            }))
            .when(can_undo, |el| {
                el.on_action(cx.listener(|this, _: &crate::UndoProject, window, cx| {
                    this.project_command(Command::Undo, window, cx)
                }))
            })
            .when(can_redo, |el| {
                el.on_action(cx.listener(|this, _: &crate::RedoProject, window, cx| {
                    this.project_command(Command::Redo, window, cx)
                }))
            })
            .when(editable, |el| {
                el.on_action(cx.listener(|this, _: &crate::SaveProject, window, cx| {
                    this.project_command(Command::Save, window, cx)
                }))
                .on_action(cx.listener(
                    |this, _: &crate::SaveAsProject, window, cx| this.save_as(window, cx),
                ))
            })
            .when(pending, |el| {
                el.on_action(cx.listener(|this, _: &crate::ApplyProject, window, cx| {
                    this.project_command(Command::Apply, window, cx)
                }))
                .on_action(cx.listener(
                    |this, _: &crate::DiscardProject, window, cx| {
                        this.project_command(Command::Discard, window, cx)
                    },
                ))
            })
            .on_action(cx.listener(|this, _: &crate::ResetLayout, window, cx| {
                if this.settle_editor_drafts(window, cx) {
                    this.layout(window, cx);
                }
            }))
            .when(area.has_dock(DockPlacement::Right), |el| {
                el.on_action(cx.listener(|this, _: &crate::ToggleRightDock, window, cx| {
                    this.area.update(cx, |area, cx| {
                        area.toggle_dock(DockPlacement::Right, window, cx)
                    })
                }))
            })
            .when(area.has_dock(DockPlacement::Bottom), |el| {
                el.on_action(
                    cx.listener(|this, _: &crate::ToggleBottomDock, window, cx| {
                        if !this.settle_score_editor(window, cx) {
                            return;
                        }
                        this.area.update(cx, |area, cx| {
                            area.toggle_dock(DockPlacement::Bottom, window, cx)
                        })
                    }),
                )
            })
            .when(self.can_toggle_playback(cx), |el| {
                el.on_action(
                    cx.listener(|this, _: &ToggleCsd, window, cx| this.toggle_csd(window, cx)),
                )
            })
            .when(editable, |el| {
                el.on_action(
                    cx.listener(|this, _: &crate::ToggleFollow, _, cx| this.toggle_follow(cx)),
                )
            })
            .when(can_cue, |el| {
                use transport::Cue;
                el.on_action(cx.listener(|this, _: &crate::PreviousMarker, w, cx| {
                    this.cue(Cue::Previous, w, cx)
                }))
                .on_action(
                    cx.listener(|this, _: &crate::NextMarker, w, cx| this.cue(Cue::Next, w, cx)),
                )
                .on_action(
                    cx.listener(|this, _: &crate::Rewind, w, cx| this.cue(Cue::Rewind, w, cx)),
                )
                .on_action(
                    cx.listener(|this, _: &crate::ToggleLoop, w, cx| this.cue(Cue::Loop, w, cx)),
                )
            })
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(crate::menus::row(window, cx, checks))
            })
            .child(self.transport_bar(transport::Layout::new(window), cx))
            .child(div().min_h_0().flex_1().child(self.area.clone()))
    }
}

#[cfg(test)]
mod docking_test;

#[cfg(test)]
mod files_test;

#[cfg(test)]
mod orchestra_test;

#[cfg(test)]
mod score_editor_test;

#[cfg(test)]
mod transport_test;

#[cfg(test)]
mod zoom_test;
