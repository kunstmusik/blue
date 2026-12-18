#[path = "files.rs"]
pub(crate) mod files;
#[path = "orchestra.rs"]
mod orchestra;
use orchestra::Orchestra;
#[path = "timeline.rs"]
mod timeline;
use timeline::{PickScore, SetMarker, SetPlacement, SetRange, SetStructure, Timeline};
#[path = "transport.rs"]
pub(crate) mod transport;

use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::Player,
    panels::{Output, ScoreEditor, Syntax},
    project::{Command, Preview, ProjectDetails, Selection, Target, Unavailable},
};
use gpui_kit::{
    component::{ActiveTheme, dock::*},
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

struct Pane {
    title: &'static str,
    focus: FocusHandle,
    content: AnyView,
}

impl EventEmitter<PanelEvent> for Pane {}
impl Focusable for Pane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for Pane {
    fn panel_name(&self) -> &'static str {
        self.title
    }
    fn closable(&self, _: &App) -> bool {
        false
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
            .text_size(rems(13. / 16.))
            .when(
                self.content.entity_type() == std::any::TypeId::of::<Unavailable>()
                    || self.content.entity_type() == std::any::TypeId::of::<Timeline>()
                    || self.content.entity_type() == std::any::TypeId::of::<ScoreEditor>()
                    || self.content.entity_type() == std::any::TypeId::of::<Orchestra>(),
                |el| el.track_focus(&self.focus),
            )
            .child(self.content.clone())
    }
}

fn pane(title: &'static str, view: impl Into<AnyView>, cx: &mut App) -> Entity<Pane> {
    cx.new(|cx| Pane {
        title,
        content: view.into(),
        focus: cx.focus_handle(),
    })
}

enum Playback {
    SourceOnly(Entity<Source>),
    Editor(Entity<Source>, Option<PathBuf>),
    Project(Entity<Preview>),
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
    score_editor: Option<PanelId>,
}

pub struct Workbench {
    extents: [DockExtent; 2],
    geometry: Option<(Size<Pixels>, f32)>,
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    timeline: Option<Entity<Timeline>>,
    project_panels: Option<ProjectPanels>,
    playback: Playback,
    player: Entity<Player>,
    output: PanelId,
    picking: bool,
    focus: FocusHandle,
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
        cx.observe_in(&player, window, |this, player, window, cx| {
            if player.read(cx).failed {
                this.show_output(window, cx);
            }
            cx.notify();
        })
        .detach();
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
                    cx.subscribe_in(&score, window, |this, _, event: &PickScore, window, cx| {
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
                    })
                    .detach();
                    cx.subscribe_in(&score, window, |this, _, event: &SetRange, window, cx| {
                        let label = if event.0.range.end < 0. {
                            "Set render start"
                        } else {
                            "Set render range"
                        };
                        this.project_command(Command::Transport(&event.0, label), window, cx);
                    })
                    .detach();
                    cx.subscribe_in(&score, window, |this, _, event: &SetMarker, window, cx| {
                        use blue_data::project::{MarkerEdit, ProjectOperation};
                        let label = match &event.0.op {
                            MarkerEdit::Add { .. } => "Add Marker",
                            MarkerEdit::Move { .. } => "Move Marker",
                            MarkerEdit::Rename { .. } => "Rename Marker",
                            MarkerEdit::Remove { .. } => "Remove Marker",
                            MarkerEdit::SetSnapEnabled { .. } => "Toggle Snap",
                            MarkerEdit::SetSnapValue { .. } => "Change Snap Value",
                            MarkerEdit::SetMarkersVisible { .. } => "Toggle Markers",
                            MarkerEdit::Restore(_) => return,
                        };
                        let edit = ProjectOperation::Marker(event.0.clone());
                        this.project_command(Command::Operation(&edit, label), window, cx);
                    })
                    .detach();
                    cx.subscribe_in(
                        &score,
                        window,
                        |this, _, event: &SetPlacement, window, cx| {
                            use blue_data::project::{PlacementEdit, ProjectOperation};
                            let label = match &event.0.op {
                                PlacementEdit::Move { .. } => "Move Score Object",
                                PlacementEdit::ResizeLeft { .. }
                                | PlacementEdit::ResizeRight { .. } => "Resize Score Object",
                                PlacementEdit::Restore(_) => return,
                            };
                            let edit = ProjectOperation::Placement(event.0.clone());
                            this.project_command(Command::Operation(&edit, label), window, cx);
                        },
                    )
                    .detach();
                    cx.subscribe_in(
                        &score,
                        window,
                        |this, _, event: &SetStructure, window, cx| {
                            use blue_data::project::{ProjectOperation, StructureEdit};
                            let label = match &event.0.op {
                                StructureEdit::Create { .. } => "Add GenericScore",
                                StructureEdit::Duplicate { .. } => "Duplicate GenericScore",
                                StructureEdit::Delete { .. } => "Delete GenericScore",
                                StructureEdit::Restore(_) => return,
                            };
                            let edit = ProjectOperation::Structure(event.0.clone());
                            this.project_command(Command::Operation(&edit, label), window, cx);
                        },
                    )
                    .detach();
                    cx.observe(&score, |_, _, cx| cx.notify()).detach();
                    timeline = Some(score.clone());
                    let tab = pane("Score", score, cx);
                    timeline_pane = Some(tab.clone());
                    center.push(tab);
                    let orchestra = cx.new(|cx| Orchestra::new(preview.clone(), cx));
                    center.push(pane("Orchestra", orchestra, cx));
                    let editor = cx.new(|cx| ScoreEditor::new(preview.clone(), cx));
                    let editor = pane("Score Object Editor", editor, cx);
                    score_editor = Some(editor.entity_id().into());
                    bottom.push(editor);
                    cx.subscribe_in(&preview, window, Self::select_project_target)
                        .detach();
                    cx.observe_in(&preview, window, |_, project, window, cx| {
                        let p = project.read(cx);
                        window.set_window_edited(
                            p.pending(cx) || p.history().is_some_and(|h| h.dirty()),
                        );
                        cx.notify();
                    })
                    .detach();
                }
                let generated = cx.new(|cx| Self::project_pane(&preview, window, cx));
                let first = timeline_pane.as_ref().unwrap_or(&generated);
                window.focus(&Focusable::focus_handle(first, cx), cx);
                center.push(generated.clone());
                let details = cx.new(|cx| ProjectDetails::new(preview.clone(), cx));
                let details = pane("Project details", details, cx);
                project_panels = Some(ProjectPanels {
                    generated,
                    details: details.entity_id().into(),
                    score_editor,
                });
                right.push(details);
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
                    title: if playable { "CSD" } else { "Source" },
                    focus,
                    content: source.clone().into(),
                }));
                let syntax = cx.new(|cx| {
                    cx.observe(&source, |_, _, cx| cx.notify()).detach();
                    Syntax(source.clone())
                });
                bottom.push(pane("Syntax", syntax, cx));
                if playable {
                    Playback::Editor(source, directory)
                } else {
                    Playback::SourceOnly(source)
                }
            }
        };
        let output = cx.new(|cx| {
            cx.observe(&player, |_, _, cx| cx.notify()).detach();
            Output(player.clone())
        });
        let output_pane = pane("Output", output, cx);
        let output = PanelId::from(output_pane.entity_id());
        bottom.push(output_pane);
        let groups = [
            (DockPlacement::Center, center),
            (DockPlacement::Right, right),
            (DockPlacement::Bottom, bottom),
        ];
        let mut this = Self {
            extents: Self::default_extents(&playback, cx),
            geometry: None,
            area,
            groups,
            timeline,
            project_panels,
            playback,
            player,
            output,
            picking: false,
            focus: cx.focus_handle(),
        };
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |s, cx| s.should_close(window, cx))
                .unwrap_or(true)
        });
        if cfg!(target_os = "macos") {
            // Only the active workbench owns the native Playback checkmarks.
            cx.observe_window_activation(window, |_, _, cx| cx.notify())
                .detach();
        }
        cx.on_focus_lost(window, |s, window, cx| {
            // The previous focus handle may still be alive inside a hidden dock.
            window.focus(&s.focus, cx);
            window.defer(cx, |window, _| window.refresh());
        })
        .detach();
        this.layout(window, cx);
        this
    }

    // Keep each view alive across moves and resets, including its local undo stack.
    fn layout(&mut self, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for (placement, group) in &self.groups {
                if group.is_empty() {
                    area.remove_dock(*placement, window, cx);
                    continue;
                }
                let mut tabs = DockLayout::tabs();
                for pane in group {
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
        let scale = window.rem_size() / px(16.);
        let previous = self.geometry.replace((viewport, scale));
        if previous == self.geometry {
            return;
        }
        let old_scale = previous.map_or(scale, |(_, factor)| factor);
        self.area.update(cx, |area, cx| {
            let top = transport::Layout::new(window).height_rem() + crate::menus::ROW_REM;
            let height = (viewport.height - window.rem_size() * top).max(px(0.));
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

    fn project_pane(preview: &Entity<Preview>, window: &mut Window, cx: &mut App) -> Pane {
        if let Some(csd) = preview.read(cx).csd() {
            let source = cx.new(|cx| Source::generated(&csd, window, cx));
            Pane {
                title: "Generated CSD",
                focus: source.read(cx).editor.focus_handle(cx),
                content: source.into(),
            }
        } else {
            let error = cx.new(|_| Unavailable(preview.clone()));
            Pane {
                title: if preview.read(cx).java_enabled() {
                    "Generated CSD"
                } else {
                    "Project error"
                },
                focus: cx.focus_handle(),
                content: error.into(),
            }
        }
    }

    fn select_project_target(
        &mut self,
        project: &Entity<Preview>,
        selection: &Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !project.read(cx).selection_is_current(selection, cx) {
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
            && let Some(editor) = panels.score_editor
        {
            self.show_panel(panels.details, window, cx);
            self.show_panel(editor, window, cx);
        }
        project.update(cx, |p, cx| {
            p.accept_selection(&selection.target, window, cx)
        });
    }

    // Take a snapshot outside Timeline's update so the document command can
    // complete synchronously before a pending save, history move or close.
    fn settle_marker_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(timeline) = self.timeline.clone() else {
            return true;
        };
        if let Some(patch) = timeline.read(cx).marker_rename_patch(cx) {
            let edit = blue_data::project::ProjectOperation::Marker(patch);
            if !self.run_project_command(Command::Operation(&edit, "Rename Marker"), window, cx) {
                return false;
            }
        }
        timeline.update(cx, |t, cx| t.finish_marker_rename(window, cx));
        true
    }

    fn project_command(&mut self, cmd: Command<'_>, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(preview) = &self.playback else {
            return;
        };
        if matches!(cmd, Command::Save) {
            if self.picking {
                return;
            }
            if preview.read(cx).path().is_none() {
                self.save_as(window, cx);
                return;
            }
        }
        if matches!(
            cmd,
            Command::Save
                | Command::SaveAs(_)
                | Command::Undo
                | Command::Redo
                | Command::Apply
                | Command::Discard
        ) && !self.settle_marker_rename(window, cx)
        {
            return;
        }
        self.run_project_command(cmd, window, cx);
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
        if matches!(
            cmd,
            Command::Apply | Command::Save | Command::SaveAs(_) | Command::Operation(..)
        ) && !success
        {
            let message = preview.read(cx).message.clone();
            files::alert(&message, window, cx);
        }
        if changed {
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
        let was_playing = self.player.read(cx).active();
        if !self.settle_marker_rename(window, cx) || (was_playing && !self.player.read(cx).active())
        {
            return;
        }
        if !self.player.read(cx).active()
            && let Playback::Project(preview) = &self.playback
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
        self.player.update(cx, |player, cx| {
            if player.active() {
                player.stop();
                cx.notify();
            } else {
                match &self.playback {
                    Playback::SourceOnly(_) => {}
                    Playback::Editor(source, dir) => {
                        let text = source.read(cx).editor.read(cx).value();
                        player.start(&text, dir.as_deref(), cx);
                    }
                    Playback::Project(preview) => {
                        let preview = preview.read(cx);
                        if let Some(csd) = preview.csd() {
                            let dir = preview.directory().map(PathBuf::from);
                            let looping =
                                preview.transport().is_some_and(|t| t.patch.range.looping);
                            player.start_project(&csd, dir.as_deref(), looping, cx);
                        }
                    }
                }
            }
        });
    }

    fn show_output(&self, window: &mut Window, cx: &mut App) {
        self.show_panel(self.output, window, cx);
    }

    fn show_panel(&self, panel: PanelId, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for place in [DockPlacement::Bottom, DockPlacement::Right] {
                if area
                    .layout(place)
                    .is_some_and(|tree| tree.contains_panel(panel))
                    && !area.is_dock_open(place)
                {
                    area.toggle_dock(place, window, cx);
                }
            }
            area.select_panel(panel, window, cx);
        });
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reflow(window, cx);
        let p = match &self.playback {
            Playback::Project(project) => Some(project.read(cx)),
            _ => None,
        };
        let history = p.and_then(Preview::history);
        let pending = p.is_some_and(|p| p.pending(cx));
        let editable = history.is_some();
        let can_cue = p.is_some_and(|p| p.transport().is_some() && p.can_set_range(cx));
        let marker_renaming = self
            .timeline
            .as_ref()
            .is_some_and(|timeline| timeline.read(cx).marker_renaming());
        let can_undo =
            !pending && (marker_renaming || history.is_some_and(|h| h.undo_label().is_some()));
        let can_redo = !pending && history.is_some_and(|h| h.redo_label().is_some());
        let checks = crate::menus::PlaybackChecks {
            follow: self.follow(cx),
            looping: p
                .and_then(Preview::transport)
                .is_some_and(|t| t.patch.range.looping),
        };
        if cfg!(target_os = "macos") && window.is_window_active() {
            crate::menus::sync_native(checks, cx);
        }
        let area = self.area.read(cx);
        div()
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
            .on_action(
                cx.listener(|this, _: &crate::ShowOutput, window, cx| this.show_output(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &crate::ResetLayout, window, cx| this.layout(window, cx)),
            )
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
#[path = "docking_test.rs"]
mod docking_test;

#[cfg(test)]
#[path = "files_test.rs"]
mod files_test;

#[cfg(test)]
#[path = "orchestra_test.rs"]
mod orchestra_test;

#[cfg(test)]
#[path = "score_editor_test.rs"]
mod score_editor_test;

#[cfg(test)]
#[path = "transport_test.rs"]
mod transport_test;

#[cfg(test)]
#[path = "zoom_test.rs"]
mod zoom_test;
