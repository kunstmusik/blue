mod clipboard;
mod dock_commands;
mod frame_actions;
mod frames;
mod geometry;
mod inspector;
mod listeners;
mod locations;
mod movement;
mod origin;
pub(crate) mod preferences;
mod presentation;
mod rail;
pub(crate) mod registry;
use registry::PanelKey;
pub(crate) mod pattern_editor;
pub(crate) mod piano_roll;
mod properties;
mod score_panel;
mod snap;
use inspector::{Inspector, PaneActivity};
use score_panel::ScorePanel;
mod arrangement;
mod bsb;
mod effects;
pub(crate) mod files;
mod mixer;
mod orchestra;
use crate::style::unit;
use orchestra::Orchestra;
mod timeline;
use timeline::{PickScore, SelectScores, Timeline};
pub(crate) mod transport;

use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::{MeterLayout, Player},
    panels::{Output, ScoreEditor, Syntax},
    project::{
        Command, PlaybackCompletion, PlaybackScope, ProjectDetails, ProjectEditor, Selection,
        Target, Unavailable,
    },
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
    owner: WeakEntity<Workbench>,
    drag_origin: Option<NodeId>,
    floating: bool,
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
        // Kit's built-in close removes a panel synchronously. Floating frames
        // must first run the owning project's draft guard.
        !self.floating && self.key.closable()
    }
}
impl Panel for Pane {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tab_title(cx)
    }
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        if self.floating {
            return None;
        }
        movement::drag_grip(self, window, cx)
    }
    fn dropdown_menu(
        &mut self,
        menu: component::menu::PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> component::menu::PopupMenu {
        self.dock_menu(menu, window, cx)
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
    cx: &mut Context<Workbench>,
) -> Entity<Pane> {
    let owner = cx.weak_entity();
    cx.new(|cx| Pane::new(key, view, focus_policy, owner, cx))
}

impl Pane {
    fn new(
        key: PanelKey,
        view: impl Into<AnyView>,
        focus_policy: PaneFocus,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            owner,
            drag_origin: None,
            floating: false,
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

/// The inline owner has already validated its field and its presentation.
/// Other fields must stay recoverable until this publication succeeds.
#[derive(Clone, Copy)]
enum PreparedField<'a> {
    Mixer,
    MixerControl,
    Effect(&'a str),
}

pub struct Workbench {
    main_window: AnyWindowHandle,
    frames: frames::Frames,
    preferences: preferences::Preferences,
    extents: [DockExtent; 3],
    edge_drag: Option<movement::EdgeDrag>,
    rails: Entity<presentation::Rails>,
    geometry: Option<(Size<Pixels>, f32)>,
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    locations: locations::PanelLocations,
    timeline: Option<Entity<Timeline>>,
    orchestra: Option<Entity<Orchestra>>,
    mixer: Option<Entity<mixer::MixerPanel>>,
    effects: effects::Interfaces,
    project_panels: Option<ProjectPanels>,
    playback: Playback,
    player: Entity<Player>,
    output: PanelId,
    picking: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workbench {
    fn prepare_mixer_control(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Reject competing text before settling any editor.
        // A pristine editor still needs to release its old revision.
        self.allow_publication(Some(PreparedField::MixerControl), false, window, cx)
            && self.settle_timeline_edits(window, cx)
    }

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
        let rails = cx.new(|_| presentation::Rails::default());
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
        let mut subscriptions = vec![Self::observe_main(
            cx,
            &player,
            window,
            |this, player, window, cx| {
                if Self::owns_window(window, cx) {
                    // Keep one clock for all meter holds, even while a tab is
                    // hidden. Only a visible Mixer can request a repaint.
                    if let Some(mixer) = &this.mixer {
                        mixer.update(cx, |mixer, cx| mixer.update_meters(cx));
                    }
                    // A background failure must not displace a sibling tab
                    // that still owns unsaved text. Output remains available.
                    if player.read(cx).failed && !this.mixer_editing(cx) {
                        this.show_output(window, cx);
                    }
                    cx.notify();
                }
            },
        )];
        // A close approved by a prompt can bypass the direct close command.
        // Cancel on actual removal even if another handle still owns the player.
        let window_id = window.window_handle().window_id();
        let closing_player = player.downgrade();
        let owner = cx.weak_entity();
        subscriptions.push(cx.on_release(|this, cx| {
            this.cancel_media_observation(cx);
            this.effects.reset(cx);
            this.reset_frames(cx)
        }));
        subscriptions.push(cx.on_window_closed(move |cx, closed| {
            if closed == window_id {
                let _ = closing_player.update(cx, |player, _| player.stop());
                let _ = owner.update(cx, |this, cx| {
                    this.cancel_media_observation(cx);
                    this.effects.reset(cx);
                    this.reset_frames(cx)
                });
            }
        }));
        let mut timeline = None;
        let mut orchestra = None;
        let mut mixer = None;
        let mut project_panels = None;
        let playback = match input {
            Input::Project(preview) => {
                preview.identify(window);
                if preview.history().is_some()
                    && let Some(path) = preview.path()
                {
                    crate::recents::record(path, cx);
                }
                let root = cx.entity_id();
                let preview = cx.new(|cx| {
                    let mut preview = *preview;
                    preview.reset_draft(window, cx);
                    preview.bind_media(window.window_handle(), root, cx);
                    preview
                });
                let mut timeline_pane = None;
                let mut score_editor = None;
                if let Some(history) = preview.read(cx).history() {
                    let groups = history.document().keyed_score_timeline();
                    let score =
                        cx.new(|cx| Timeline::new(preview.clone(), groups, player.clone(), cx));
                    subscriptions.push(Self::subscribe_main(
                        cx,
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
                    subscriptions.push(Self::subscribe_main(
                        cx,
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
                    subscriptions.push(Self::subscribe_main(
                        cx,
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
                    subscriptions.push(Self::subscribe_main(
                        cx,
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
                    subscriptions.push(Self::subscribe_main(
                        cx,
                        &score,
                        window,
                        Self::score_clipboard_command,
                    ));
                    subscriptions.push(Self::subscribe_main(
                        cx,
                        &score,
                        window,
                        |this, _, operation: &ProjectOperation, window, cx| {
                            this.project_command(operation.clone().into(), window, cx);
                        },
                    ));
                    subscriptions.push(Self::observe_main(
                        cx,
                        &score,
                        window,
                        |this, _, window, cx| {
                            this.sync_native_menu(window, cx);
                            cx.notify();
                        },
                    ));
                    timeline = Some(score.clone());
                    let tab = pane(PanelKey::Score, score, PaneFocus::TrackContainer, cx);
                    timeline_pane = Some(tab.clone());
                    center.push(tab);
                    let owner = cx.weak_entity();
                    let instruments = cx.new(|cx| Orchestra::new(preview.clone(), owner, cx));
                    let orchestra_tab = pane(
                        PanelKey::Orchestra,
                        instruments.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.push(Self::subscribe_main(
                        cx,
                        &orchestra_tab,
                        window,
                        |this, _, _: &PaneActivity, window, cx| {
                            this.orchestra_layout_changed(cx);
                            this.reflow(window, cx);
                        },
                    ));
                    subscriptions.extend(Self::bind_arrangement(
                        &instruments,
                        orchestra_tab.entity_id().into(),
                        window,
                        cx,
                    ));
                    orchestra = Some(instruments);
                    let owner = cx.weak_entity();
                    mixer = Some(
                        cx.new(|cx| mixer::MixerPanel::new(preview.clone(), owner, &player, cx)),
                    );
                    center.push(orchestra_tab);
                    score_editor = Some(ScorePanel::install(
                        &preview,
                        &area,
                        &rails,
                        &mut bottom,
                        &mut subscriptions,
                        window,
                        cx,
                    ));
                    subscriptions.push(Self::subscribe_main(
                        cx,
                        &preview,
                        window,
                        Self::select_project_target,
                    ));
                }
                subscriptions.push(Self::observe_main(
                    cx,
                    &preview,
                    window,
                    |this, _, window, cx| {
                        if Self::owns_window(window, cx) {
                            this.refresh_inspector(window, cx);
                            this.update_edited(window, cx);
                            this.sync_native_menu(window, cx);
                            cx.notify();
                        }
                    },
                ));
                let owner = cx.weak_entity();
                let generated = cx.new(|cx| Self::project_pane(&preview, owner, window, cx));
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
                let owner = cx.weak_entity();
                center.push(cx.new(|_| Pane {
                    owner,
                    drag_origin: None,
                    floating: false,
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
        if let Some(view) = &mixer {
            let tab = pane(PanelKey::Mixer, view.clone(), PaneFocus::TrackContainer, cx);
            let id = tab.entity_id().into();
            // Layer and marker editors publish on blur and relinquish their text.
            // Prevent them from starting while Mixer has a competing draft.
            let mut editing = false;
            subscriptions.push(Self::observe_main(
                cx,
                view,
                window,
                move |this, _, window, cx| {
                    let next = this.mixer_editing(cx);
                    if editing == next {
                        return;
                    }
                    editing = next;
                    if let Some(timeline) = &this.timeline {
                        timeline.update(cx, |t, _| t.mixer_draft = editing);
                    }
                    this.update_edited(window, cx);
                    cx.notify();
                },
            ));
            subscriptions.push(Self::subscribe_main(
                cx,
                &tab,
                window,
                |this, _, _: &PaneActivity, _, cx| this.mixer_layout_changed(cx),
            ));
            subscriptions.push(Self::subscribe_main(
                cx,
                view,
                window,
                |this, _, event: &mixer::FinishDraft, window, cx| {
                    this.settle_mixer(Some(event.0), window, cx);
                },
            ));
            subscriptions.push(Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &mixer::Request, window, cx| {
                    if this.active_panel(id, cx)
                        && let Some(request) = this.prepare_mixer_request(
                            request,
                            view,
                            this.panel_window(id, cx),
                            window,
                            cx,
                        )
                        && this.prepare_mixer_control(window, cx)
                        && this.active_panel(id, cx)
                        && request.current(view.read(cx), this.panel_window(id, cx), cx)
                        && this.run_prepared_project_command(
                            request.op.clone().into(),
                            Some(PreparedField::MixerControl),
                            window,
                            cx,
                        )
                    {
                        this.in_panel_window(id, window, cx, |window, cx| {
                            view.update(cx, |v, cx| {
                                v.follow_move(&request.op, window, cx);
                                v.follow_send(&request.op, window, cx);
                            });
                        });
                    } else {
                        view.update(cx, |v, cx| v.reject_send(&request.op, cx));
                    }
                },
            ));
            subscriptions.push(Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &mixer::RoutingRequest, window, cx| {
                    this.publish_mixer_routing(id, view, request, window, cx);
                },
            ));
            subscriptions.push(Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &mixer::OpenEffect, window, cx| {
                    if this.active_panel(id, cx)
                        && request.current(view.read(cx), this.panel_window(id, cx), cx)
                    {
                        match request.view {
                            mixer::EffectView::Interface => {
                                this.open_effect(&request.target, window, cx)
                            }
                            mixer::EffectView::Definition => {
                                if !this.ready_for_arrangement(window, cx)
                                    || !this.settle_timeline_edits(window, cx)
                                    || !this.active_panel(id, cx)
                                    || !request.current(
                                        view.read(cx),
                                        this.panel_window(id, cx),
                                        cx,
                                    )
                                {
                                    return;
                                }
                                let Playback::Project(project) = &this.playback else {
                                    return;
                                };
                                let owner = cx.weak_entity();
                                this.in_panel_window(id, window, cx, |win, cx| {
                                    effects::definition::open(
                                        owner,
                                        project.clone(),
                                        request.clone(),
                                        win,
                                        cx,
                                    )
                                });
                            }
                        }
                    }
                },
            ));
            subscriptions.extend(Self::bind_mixer_transfers(id, view, window, cx));
            bottom.push(tab);
        }
        let groups = [
            (DockPlacement::Center, center),
            (DockPlacement::Right, right),
            (DockPlacement::Bottom, bottom),
        ];
        subscriptions.extend([
            cx.observe(&area, |this, _, cx| this.dock_changed(cx)),
            Self::subscribe_main(cx, &area, window, |this, _, _: &DockEvent, window, cx| {
                if Self::owns_window(window, cx) {
                    this.clean_docks(window, cx);
                }
            }),
            Self::observe_main(cx, &rails, window, |this, _, window, cx| {
                this.geometry = None;
                this.reflow(window, cx);
                this.score_panel_layout_changed(cx);
                this.schedule_layout(cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel_edge_drag(window, cx);
                } else if Self::owns_window(window, cx) {
                    this.refresh_media(cx);
                }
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
            main_window: window.window_handle(),
            frames: Default::default(),
            preferences: Default::default(),
            extents: Self::default_extents(&playback, cx),
            geometry: None,
            edge_drag: None,
            rails,
            area,
            groups,
            locations: Default::default(),
            timeline,
            orchestra,
            mixer,
            effects: Default::default(),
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
        this.restore_preferences(window, cx);
        // The native window can survive replacement of its Kit root. A test,
        // menu or pending prompt may still hold the retired shell.
        cx.defer_in(window, |this, window, cx| {
            if Self::owns_window(window, cx)
                && let Some(Some(root)) = window.root::<component::Root>()
            {
                this._subscriptions
                    .push(cx.observe_release(&root, |this, _, cx| {
                        this.cancel_media_observation(cx);
                        this.effects.reset(cx);
                        this.reset_frames(cx);
                    }));
            }
        });
        this
    }

    fn owns_window(window: &Window, cx: &Context<Self>) -> bool {
        crate::window_content_id(window, cx) == Some(cx.entity_id())
    }

    fn owns_project_window(&self, window: &Window, cx: &Context<Self>) -> bool {
        Self::owns_window(window, cx) || self.frames.owns_content(window, cx)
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
    fn layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edge_drag(window, cx);
        self.reset_frames(cx);
        self.frames_changed(cx);
        self.clear_rails(cx);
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
        // Offer the bottom slideout on mixer projects while keeping the
        // existing score layout for projects that have no active mixer.
        let offer_mixer = self.mixer.as_ref().is_some_and(|v| v.read(cx).enabled());
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            area.remove_dock(DockPlacement::Left, window, cx);
            for (placement, group) in &self.groups {
                if group.is_empty() {
                    area.remove_dock(*placement, window, cx);
                    continue;
                }
                let mut tabs = DockLayout::tabs();
                for pane in group.iter().filter(|pane| {
                    let key = pane.read(cx).key;
                    key.initial() || (offer_mixer && key == PanelKey::Mixer)
                }) {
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
        if offer_mixer && let Some(pane) = self.pane_for(PanelKey::Mixer, cx) {
            self.minimize(pane.entity_id().into(), false, window, cx);
        }
        self.default_rails(window, cx);
        self.extents = Self::default_extents(&self.playback, cx);
        self.geometry = None;
        self.reflow(window, cx);
    }

    fn project_pane(
        preview: &Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        window: &mut Window,
        cx: &mut App,
    ) -> Pane {
        if let Some(csd) = preview.read(cx).csd() {
            let source = cx.new(|cx| Source::generated(&csd, window, cx));
            Pane {
                owner,
                drag_origin: None,
                floating: false,
                key: PanelKey::Generated,
                title: "Generated CSD",
                focus: source.read(cx).editor.focus_handle(cx),
                content: source.into(),
                focus_policy: PaneFocus::LeaveUntracked,
            }
        } else {
            let error = cx.new(|_| Unavailable(preview.clone()));
            Pane {
                owner,
                drag_origin: None,
                floating: false,
                key: PanelKey::Generated,
                title: if preview.read(cx).host_enabled() {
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
        if !self.owns_project_window(window, cx)
            || !project.read(cx).selection_is_current(selection, cx)
        {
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
        let focus_target = match selection.target {
            Target::Score(_) => PanelKey::ScoreEditor,
            Target::Instrument(_) => PanelKey::Orchestra,
            Target::Scores(_) | Target::Object(_) => PanelKey::Score,
        };
        self.in_view_window(focus_target, window, cx, |window, cx| {
            project.update(cx, |p, cx| {
                p.accept_selection(&selection.target, window, cx)
            })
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
                self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
                    window.focus(&timeline.read(cx).surface_focus(), cx);
                });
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
        self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
            timeline.update(cx, |t, cx| {
                t.finish_marker_rename(window, cx);
                t.finish_layer_activity(window, cx);
            });
        })
        .is_some()
    }

    fn timeline_renaming(&self, cx: &App) -> bool {
        self.timeline.as_ref().is_some_and(|timeline| {
            let timeline = timeline.read(cx);
            timeline.marker_renaming() || timeline.layer_renaming()
        })
    }

    fn redo_blocked_by_draft(&self, cx: &App) -> bool {
        self.mixer_editing(cx)
            || self.score_editor_draft(cx)
            || self.arrangement_dirty(cx)
            || self.effect_dirty(cx)
    }

    fn history_actions(&self, project: Option<&ProjectEditor>, cx: &App) -> (bool, bool) {
        let Some(history) = project
            .filter(|p| !p.pending(cx))
            .and_then(ProjectEditor::history)
        else {
            return (false, false);
        };
        let blocks_redo = self.redo_blocked_by_draft(cx);
        let can_undo = blocks_redo
            || self.property_draft(cx)
            || self.timeline_renaming(cx)
            || history.undo_label().is_some();
        let can_redo = !blocks_redo && history.redo_label().is_some();
        (can_undo, can_redo)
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
        if !self.owns_project_window(window, cx) {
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
        // The separate Details and Orchestra buffer can temporarily disable
        // inspector and roll inputs. Discard must leave their drafts intact.
        if matches!(cmd, Command::Discard)
            && preview.read(cx).pending(cx)
            && (self.score_editor_draft(cx)
                || self.property_draft(cx)
                || self.arrangement_editing(cx)
                || self.mixer_editing(cx)
                || self.effect_editing(cx))
        {
            return self.run_project_command(cmd, window, cx);
        }
        // Publishing an editor draft would drop the redo branch before we
        // could replay it. Leave both intact for an explicit choice.
        if matches!(cmd, Command::Redo) && self.redo_blocked_by_draft(cx) {
            return false;
        }
        // Publishing a property changes the revision. A previously prepared
        // gesture must then wait for a new press on the current geometry.
        if matches!(
            &cmd,
            Command::Operation(op, _) if matches!(op.as_ref(),
                ProjectOperation::PatternGrid(_) | ProjectOperation::PianoRoll(_)
            )
        ) && self.timeline_renaming(cx)
        {
            self.settle_timeline_edits(window, cx);
            return false;
        }
        if matches!(cmd, Command::Operation(..))
            && (self.mixer_editing(cx)
                || self.property_draft(cx)
                || self.score_editor_draft(cx)
                || self.arrangement_dirty(cx)
                || self.effect_dirty(cx))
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
            self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
                timeline.update(cx, |t, cx| t.finish_layer_activity(window, cx));
            });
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
        self.run_prepared_project_command(cmd, None, window, cx)
    }

    // A conflicting owner must be caught before validation that may close
    // a field, and again at publication when the prepared command arrives.
    fn allow_publication(
        &self,
        field: Option<PreparedField<'_>>,
        arrangement: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let effect = match field {
            Some(PreparedField::Effect(target)) => Some(target),
            _ => None,
        };
        let conflict = if self.other_effect_dirty(effect, cx) {
            Some(
                "Finish the edit in the effect window or press Escape there before applying another change.",
            )
        } else if self.mixer_editing(cx) && !matches!(field, Some(PreparedField::Mixer)) {
            Some("Finish the pending Mixer edit or press Escape in its field first.")
        } else if !arrangement && self.arrangement_dirty(cx) {
            Some(
                "Finish the edit in Orchestra or press Escape in its field before applying another change.",
            )
        } else if field.is_some()
            && (self.property_draft(cx)
                || self.score_editor_draft(cx)
                || self.timeline_renaming(cx))
        {
            Some("Finish the pending score edit or press Escape in its field first.")
        } else {
            None
        };
        if let Some(message) = conflict {
            files::alert(message, window, cx);
            return false;
        }
        true
    }

    // All operations pass here, including fields submitted from another
    // frame. Authority comes from the preparing owner, never the edit type.
    fn run_prepared_project_command(
        &mut self,
        cmd: Command<'_>,
        field: Option<PreparedField<'_>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Playback::Project(preview) = &self.playback else {
            return false;
        };
        if let Command::Operation(op, _) = &cmd
            && !self.allow_publication(
                field,
                matches!(op.as_ref(), ProjectOperation::Arrangement(_)),
                window,
                cx,
            )
        {
            return false;
        }
        // The roll form owns validation feedback. Stale transport gestures
        // are ignored silently, as before.
        let alert_on_error = match &cmd {
            Command::Apply | Command::Save | Command::SaveAs(_) => true,
            Command::Operation(operation, _) => match operation.as_ref() {
                ProjectOperation::PianoRoll(_) => !self.piano_property_draft(cx),
                ProjectOperation::Transport(_) => false,
                _ => true,
            },
            _ => false,
        };
        let replay = matches!(cmd, Command::Undo | Command::Redo);
        let focused = self.detached_draft_editors(cx);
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
        self.restore_draft_focus(focused, window, cx);
        let success = preview.read(cx).message.is_empty();
        if alert_on_error && !success {
            let message = preview.read(cx).message.clone();
            files::alert(&message, window, cx);
        }
        if changed {
            if replay && let Some(view) = &self.mixer {
                self.in_view_window(PanelKey::Mixer, window, cx, |window, cx| {
                    view.update(cx, |v, cx| v.follow_replay(window, cx));
                });
            }
            self.sync_effects(cx);
            // Coalesced observations may skip individual undo steps. Rebind
            // now so each row transition applies exactly once.
            self.sync_score_panel(window, cx);
            self.update_project_pane(window, cx);
        }
        cx.notify();
        success
    }

    fn update_project_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Playback::Project(preview), Some(panels)) = (&self.playback, &self.project_panels) {
            let tab = &panels.generated;
            self.in_panel_window(tab.entity_id().into(), window, cx, |window, cx| {
                let focused = Focusable::focus_handle(tab, cx).is_focused(window);
                tab.update(cx, |pane, cx| {
                    let mut next = Self::project_pane(preview, pane.owner.clone(), window, cx);
                    next.floating = pane.floating;
                    *pane = next;
                    cx.notify();
                });
                if focused {
                    window.focus(&Focusable::focus_handle(tab, cx), cx);
                }
            });
        }
        cx.notify();
    }

    fn refresh_media(&self, cx: &mut App) {
        if !self.player.read(cx).active()
            && let Playback::Project(project) = &self.playback
        {
            project.update(cx, |project, cx| project.refresh_media(cx));
        }
    }

    fn cancel_media_observation(&self, cx: &mut App) {
        if let Playback::Project(project) = &self.playback {
            project.update(cx, |project, _| project.cancel_media_observation());
        }
    }

    fn finish_project_playback(
        &self,
        token: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        completion: PlaybackCompletion,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Player, &str, &PlaybackScope, Option<MeterLayout>, &mut Context<Player>),
    ) {
        let preview = match &self.playback {
            Playback::Project(preview)
                if Self::owns_window(window, cx)
                    && preview.read(cx).playback_scope().as_ref() == Some(&completion.scope) =>
            {
                preview
            }
            _ => {
                self.player.update(cx, |player, cx| {
                    if player.cancel_preparation(token) {
                        cx.notify();
                    }
                });
                return;
            }
        };
        let PlaybackCompletion {
            scope,
            result,
            meter_layout,
            host_channels,
        } = completion;
        let current = self.player.update(cx, |player, cx| {
            if !player.finish_preparation(token, &result) {
                return false;
            }
            if let Ok(csd) = &result {
                start(player, csd, &scope, meter_layout, cx);
            }
            cx.notify();
            true
        });
        if current && let Some(channels) = host_channels {
            preview.update(cx, |p, cx| {
                p.accept_render_media(channels, cx);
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
                    preview.csd().is_some() || preview.host_enabled()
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
            && let Some(snapshot) = preview.read(cx).playback_snapshot()
        {
            if snapshot.has_host() {
                preview.update(cx, |preview, cx| {
                    // Only a completed, still-current render supersedes a WAV probe.
                    // Stopping preparation must leave the independent probe alive.
                    preview.generated(None);
                    cx.notify();
                });
                self.update_project_pane(window, cx);
            }
            let token = self.player.update(cx, |player, cx| {
                cx.notify();
                player.prepare()
            });
            let cancelled = token.clone();
            let jobs = self.player.read(cx).generation.clone();
            let worker = cx
                .background_executor()
                .spawn(async move { snapshot.compile(cancelled, jobs) });
            cx.spawn_in(window, async move |shell, cx| {
                let completion = worker.await;
                _ = shell.update_in(cx, |shell, window, cx| {
                    shell.finish_project_playback(
                        &token,
                        completion,
                        window,
                        cx,
                        |player, csd, scope, meters, cx| {
                            let directory = scope.directory();
                            let looping = scope.looping();
                            if let Some(meters) = meters {
                                player.start_metered_project(csd, directory, looping, meters, cx);
                            } else {
                                player.start_project(csd, directory, looping, cx);
                            }
                        },
                    );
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
        if self.queue_reveal(panel, false) || self.reveal_floating(panel, false, cx) {
            return;
        }
        let rail = self.release_rail(panel, cx).or_else(|| {
            self.frames
                .closed_origin(panel)
                .filter(|_| locations::locate(self.area.read(cx), panel).is_none())
        });
        self.area.update(cx, |area, cx| {
            if let Some(origin) = rail {
                origin.restore(pane, area, window, cx);
            } else {
                let placement = pane.read(cx).key.placement();
                self.locations.reveal(pane, placement, area, window, cx);
            }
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
        let (can_undo, can_redo) = self.history_actions(p, cx);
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
                if this.settle_frame_change(window, cx) {
                    this.reset_preferences(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::ToggleGroupZoom, window, cx| {
                if this.dismiss_overlay_for_zoom(window, cx) {
                    this.toggle_group_zoom(window, cx);
                }
            }))
            .when(area.has_dock(DockPlacement::Left), |el| {
                el.on_action(cx.listener(|this, _: &crate::ToggleLeftDock, window, cx| {
                    this.toggle_edge(DockPlacement::Left, window, cx);
                }))
            })
            .when(area.has_dock(DockPlacement::Right), |el| {
                el.on_action(cx.listener(|this, _: &crate::ToggleRightDock, window, cx| {
                    this.toggle_edge(DockPlacement::Right, window, cx)
                }))
            })
            .when(area.has_dock(DockPlacement::Bottom), |el| {
                el.on_action(
                    cx.listener(|this, _: &crate::ToggleBottomDock, window, cx| {
                        this.toggle_edge(DockPlacement::Bottom, window, cx)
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
            .child(
                self.rail_layout(
                    self.edge_drop_targets(
                        div()
                            .relative()
                            .min_h_0()
                            .min_w_0()
                            .flex_1()
                            .child(self.area.clone()),
                        window,
                        cx,
                    ),
                    window,
                    cx,
                ),
            )
    }
}

#[cfg(test)]
mod docking_test;
#[cfg(test)]
mod floating_test;

#[cfg(test)]
mod files_test;

#[cfg(test)]
mod mixer_test;
#[cfg(test)]
mod orchestra_test;

#[cfg(test)]
mod score_editor_test;

#[cfg(test)]
mod transport_test;

#[cfg(test)]
mod zoom_test;
