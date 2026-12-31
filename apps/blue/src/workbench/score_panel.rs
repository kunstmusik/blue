//! The bottom dock can outlive its current selection. Text requests are
//! checked while the original buffer and placement are still current.
mod fields;
mod scale;
mod sound_object;
use super::sound_object_editor::SoundObjectEditor;
mod timing;
use super::{
    Command, Pane, PaneActivity, PaneFocus, Playback, ProjectEditor, ProjectOperation, ScoreEditor,
    Target, Workbench, files,
    pattern_editor::{PatternEditor, PatternGridRequest, PatternTextRequest},
    piano_roll::{NoteEditRequest, PianoPropertiesRequest, PianoRollEditor},
    score_preview,
    timeline::{self, PickScore, SelectScores, Timeline},
};
use blue_data::project::PatternGridPatch;
use gpui_kit::{
    component::WindowExt,
    component::dock::{DockArea, DockPlacement, NodeId, PaneNode, PaneRef, PanelId},
    *,
};
use std::rc::Rc;

const REGIONS: [DockPlacement; 4] = [
    DockPlacement::Center,
    DockPlacement::Left,
    DockPlacement::Right,
    DockPlacement::Bottom,
];

pub(super) fn visible_tab(area: &DockArea, panel: PanelId) -> Option<(DockPlacement, NodeId)> {
    REGIONS.into_iter().find_map(|placement| {
        if placement != DockPlacement::Center && !area.is_dock_open(placement) {
            return None;
        }
        let tree = area.layout(placement)?;
        let node = tree.find_panel_node(panel)?;
        if area.is_zoomed() && area.zoomed_group() != Some(node) {
            return None;
        }
        let PaneRef::Tabs { panels, active_ix } = tree.find_node(node)?.kind() else {
            return None;
        };
        (panels.get(active_ix) == Some(&panel)).then_some((placement, node))
    })
}

pub(super) struct ScorePanelDock {
    area: WeakEntity<DockArea>,
    rails: Entity<super::presentation::Rails>,
    id: PanelId,
    main_window: AnyWindowHandle,
}

#[derive(Clone, PartialEq)]
pub(super) struct ScorePanelGeometry {
    pub(super) window: AnyWindowHandle,
    placement: DockPlacement,
    group: NodeId,
    zoomed: bool,
    overlay: bool,
    docks: [Option<Pixels>; 3],
    splits: Vec<SplitGeometry>,
}

#[derive(Clone, PartialEq)]
struct SplitGeometry {
    id: NodeId,
    axis: Axis,
    slots: Vec<(NodeId, Option<Pixels>)>,
}

// Only ancestors of the editor can change its position inside the region.
fn find_splits(node: &PaneNode, group: NodeId, splits: &mut Vec<SplitGeometry>) -> bool {
    if node.id() == group {
        return true;
    }
    if let PaneRef::Split {
        axis,
        children,
        sizes,
    } = node.kind()
        && children
            .iter()
            .any(|child| find_splits(child, group, splits))
    {
        splits.push(SplitGeometry {
            id: node.id(),
            axis,
            slots: children
                .iter()
                .map(PaneNode::id)
                .zip(sizes.iter().copied())
                .collect(),
        });
        return true;
    }
    false
}

impl ScorePanelDock {
    pub(super) fn for_panel(&self, id: PanelId) -> Self {
        Self {
            id,
            area: self.area.clone(),
            rails: self.rails.clone(),
            main_window: self.main_window,
        }
    }

    pub(super) fn geometry(&self, cx: &App) -> Option<ScorePanelGeometry> {
        let rails = self.rails.read(cx);
        let (window, area) = match rails.host(self.id) {
            Some(host) => host,
            None => (self.main_window, self.area.upgrade()?),
        };
        let area = area.read(cx);
        let slide = rails.active(self.id);
        let (placement, group) = slide
            .map(|s| (s.placement, s.node))
            .or_else(|| visible_tab(area, self.id))?;
        let zoomed = area.is_zoomed();
        let mut docks = [None; 3];
        let mut splits = Vec::new();
        if !zoomed && slide.is_none() {
            // The side docks span the full height. The bottom dock shares
            // the width left over by both sides and the height with center.
            for (i, region) in REGIONS[1..].iter().copied().enumerate() {
                let affects_editor = region == placement
                    || matches!(placement, DockPlacement::Center | DockPlacement::Bottom);
                if affects_editor && area.is_dock_open(region) {
                    docks[i] = area.dock_size(region);
                }
            }
            find_splits(area.layout(placement)?.root(), group, &mut splits);
        }
        Some(ScorePanelGeometry {
            window,
            placement,
            group,
            zoomed,
            overlay: slide.is_some(),
            docks,
            splits,
        })
    }
}

pub(super) struct ScorePanel {
    pub(super) id: PanelId,
    pub(super) pattern: Entity<PatternEditor>,
    pub(super) piano_roll: Entity<PianoRollEditor>,
    pub(super) sound_object: Entity<SoundObjectEditor>,
    pub(super) score_test: Rc<score_preview::State>,
}

impl ScorePanel {
    pub(super) fn install(
        (project, player): (&Entity<ProjectEditor>, &Entity<crate::engine::Player>),
        area: &Entity<DockArea>,
        rails: &Entity<super::presentation::Rails>,
        bottom: &mut Vec<Entity<Pane>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let pattern = cx.new(|cx| PatternEditor::new(project.clone(), window, cx));
        let tab = cx.reserve_entity();
        let id = tab.entity_id().into();
        let dock = ScorePanelDock {
            area: area.downgrade(),
            rails: rails.clone(),
            id,
            main_window: window.window_handle(),
        };
        let piano_roll =
            cx.new(|cx| PianoRollEditor::new(project.clone(), player.clone(), dock, window, cx));
        let score_test = Rc::new(score_preview::State::default());
        let owner = cx.weak_entity();
        let sound_object = cx.new(|cx| {
            SoundObjectEditor::new(
                project.clone(),
                owner,
                player,
                score_test.clone(),
                window,
                cx,
            )
        });
        let editor = cx.new(|cx| {
            ScoreEditor::new(
                project.clone(),
                pattern.clone(),
                piano_roll.clone(),
                sound_object.clone(),
                cx,
            )
        });
        subscriptions.push(Workbench::subscribe_panel(
            &sound_object,
            id,
            cx,
            Workbench::request_sound_object,
        ));
        let machine_surface = sound_object.read(cx).machine_surface().clone();
        subscriptions.push(Workbench::subscribe_panel(
            &machine_surface,
            id,
            cx,
            Workbench::request_machine_interface,
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &machine_surface,
            id,
            cx,
            Workbench::finish_machine_interface_field,
        ));
        subscriptions.extend([
            Workbench::subscribe_panel(&editor, id, cx, |this, _, request, window, cx| {
                this.test_score_object(request, window, cx);
            }),
            Workbench::subscribe_panel(&pattern, id, cx, |this, _, request, window, cx| {
                this.test_score_object(request, window, cx);
            }),
            Workbench::subscribe_panel(&piano_roll, id, cx, |this, _, request, window, cx| {
                this.test_score_object(request, window, cx);
            }),
        ]);
        let owner = cx.weak_entity();
        let tab = cx.insert_entity(tab, |cx| {
            Pane::new(
                super::PanelKey::ScoreEditor,
                editor,
                PaneFocus::TrackContainer,
                owner,
                cx,
            )
        });
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            |this, view, request: &NoteEditRequest, window, cx| {
                let owns_window = this.score_panel_in(window, cx)
                    && this
                        .score_panel()
                        .is_some_and(|panel| panel.piano_roll == *view);
                let Some(submission) = view.update(cx, |editor, cx| {
                    editor.take_request(request, owns_window, window, cx)
                }) else {
                    return;
                };
                let revision = submission.change.patch.revision;
                let op = submission.change.operation();
                if let Some(clipboard) = submission.cut {
                    if this.apply_project_command(
                        Command::Operation(Box::new(op), "Cut Piano Roll Notes"),
                        window,
                        cx,
                    ) && let Playback::Project(project) = &this.playback
                        && project
                            .read(cx)
                            .history()
                            .is_some_and(|history| history.document().revision() != revision)
                    {
                        project.update(cx, |project, cx| {
                            project.set_piano_note_clipboard(clipboard, cx)
                        });
                    }
                } else {
                    this.project_command(op.into(), window, cx);
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            Workbench::request_scale,
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            Workbench::request_field,
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            Workbench::request_piano_timing,
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            |this, view, request: &super::piano_roll::TemplateRequest, window, cx| {
                if this.score_panel_in(window, cx)
                    && this
                        .score_panel()
                        .is_some_and(|p| p.piano_roll == *view && !p.score_test.visible())
                    && view.read(cx).template_request_is_current(request, cx)
                    && this.settle_piano_properties(window, cx)
                    && request.properties
                {
                    view.update(cx, |v, cx| v.show_properties(window, cx));
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &piano_roll,
            id,
            cx,
            |this, view, request: &PianoPropertiesRequest, window, cx| {
                if this.score_panel_in(window, cx)
                    && this
                        .score_panel()
                        .is_some_and(|p| p.piano_roll == *view && !p.score_test.visible())
                    && view.read(cx).property_request_is_current(request, cx)
                    && this.settle_piano_properties(window, cx)
                {
                    if let Some(method) = request.pitch_after_settlement() {
                        // The field and the radio are two edits. Prepare the
                        // pitch request against the freshly committed roll.
                        view.update(cx, |v, cx| {
                            v.apply_pitch_after_properties(method, window, cx)
                        });
                    } else if request.show_notes() {
                        view.update(cx, |v, cx| v.show_notes_after_properties(window, cx));
                    }
                }
            },
        ));
        let mut last = (false, false);
        subscriptions.push(Workbench::observe_main(
            cx,
            &piano_roll,
            window,
            move |this, view, window, cx| {
                let editor = view.read(cx);
                let dirty = editor.has_property_draft(cx);
                let invalid = dirty && editor.has_property_error();
                if last == (dirty, invalid) || !Workbench::owns_window(window, cx) {
                    return;
                }
                last = (dirty, invalid);
                // Inline renames finish on blur before the workbench receives
                // the operation. Don't start one against an unsettled roll.
                if let Some(timeline) = &this.timeline {
                    let content_dirty = this.sound_object_draft(cx);
                    timeline.update(cx, |t, _| t.roll_draft = dirty || content_dirty);
                }
                this.guard_inspector(invalid, cx);
                this.update_edited(window, cx);
                cx.notify();
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &pattern,
            id,
            cx,
            |this, view, request: &PatternGridRequest, window, cx| {
                if request.window == window.window_handle()
                    && this.score_panel_in(window, cx)
                    && this
                        .score_panel()
                        .is_some_and(|p| p.pattern == *view && !p.score_test.visible())
                    && let Some(patch) = view.read(cx).grid_request_patch(request, cx)
                    && let Some(op) = this.pattern_operation(patch, cx)
                {
                    this.project_command(op.into(), window, cx);
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &pattern,
            id,
            cx,
            |this, view, request: &PatternTextRequest, window, cx| {
                if this.score_panel_in(window, cx)
                    && this.score_panel().is_some_and(|p| !p.score_test.visible())
                    && view.read(cx).request_is_current(request, cx)
                    && this.settle_pattern(window, cx)
                {
                    // A row command can follow a synchronous text commit.
                    // Accept only the editor's fresh, revalidated placement.
                    if let Some(patch) =
                        view.update(cx, |v, cx| v.accept_text_request(request, window, cx))
                        && let Some(op) = this.pattern_operation(patch, cx)
                    {
                        this.project_command(op.into(), window, cx);
                    }
                }
            },
        ));
        let mut sound_object_dirty = false;
        subscriptions.push(Workbench::observe_main(
            cx,
            &sound_object,
            window,
            move |this, view, window, cx| {
                let dirty = view.read(cx).has_pending_draft(cx);
                if dirty != sound_object_dirty && Workbench::owns_window(window, cx) {
                    sound_object_dirty = dirty;
                    if let Some(timeline) = &this.timeline {
                        let roll_dirty = this.piano_property_draft(cx);
                        timeline.update(cx, |t, _| t.roll_draft = dirty || roll_dirty);
                    }
                    this.update_edited(window, cx);
                    cx.notify();
                }
            },
        ));
        let mut was_dirty = false;
        subscriptions.push(Workbench::observe_main(
            cx,
            &pattern,
            window,
            move |this, view, window, cx| {
                let dirty = view.read(cx).has_draft(cx);
                if dirty != was_dirty && Workbench::owns_window(window, cx) {
                    was_dirty = dirty;
                    this.update_edited(window, cx);
                    cx.notify();
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &tab,
            id,
            cx,
            |this, _, activity: &PaneActivity, w, cx| {
                if !activity.0
                    && this
                        .score_panel()
                        .is_some_and(|p| this.active_panel(p.id, cx))
                {
                    return;
                }
                if !activity.0 {
                    this.settle_score_editor(w, cx);
                }
                if !activity.0
                    && let Some(panel) = this.score_panel()
                {
                    panel.cancel_preview(cx);
                }
            },
        ));
        bottom.push(tab);
        Self {
            id,
            pattern,
            piano_roll,
            sound_object,
            score_test,
        }
    }

    pub(super) fn cancel_preview(&self, cx: &mut App) {
        self.pattern.update(cx, |p, cx| p.cancel(cx));
        self.piano_roll.update(cx, |p, cx| p.cancel(cx));
    }

    pub(super) fn sync_project(&self, window: &mut Window, cx: &mut App) {
        self.pattern
            .update(cx, |editor, cx| editor.sync_project(window, cx));
        self.piano_roll
            .update(cx, |editor, cx| editor.sync_project(window, cx));
        self.sound_object
            .update(cx, |editor, cx| editor.sync_project(window, cx));
    }
}

impl Workbench {
    pub(super) fn bind_timeline(
        score: &Entity<Timeline>,
        panel: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 16] {
        [
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, _, event: &PickScore, window, cx| {
                    if !Self::owns_window(window, cx) {
                        return;
                    }
                    let Playback::Project(preview) = &this.playback else {
                        return;
                    };
                    preview.update(cx, |p, cx| {
                        p.request_switch(crate::project::Target::Score(event.0.clone()), window, cx)
                    });
                },
            ),
            Self::subscribe_main(
                cx,
                score,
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
            ),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, _, event: &timeline::InspectTrackClip, window, cx| {
                    if Self::owns_window(window, cx)
                        && let Playback::Project(project) = &this.playback
                    {
                        project.update(cx, |p, cx| {
                            p.request_switch(Target::TrackClip(event.0.clone()), window, cx)
                        });
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, _, event: &timeline::InspectPatternSource, window, cx| {
                    if Self::owns_window(window, cx)
                        && let Playback::Project(project) = &this.playback
                    {
                        project.update(cx, |p, cx| {
                            p.request_switch(
                                Target::PatternSource(event.0.clone(), event.1.clone()),
                                window,
                                cx,
                            )
                        });
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                score,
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
            ),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, score, event: &timeline::Navigate, window, cx| {
                    if Self::owns_window(window, cx)
                        && this.settle_timeline_edits(window, cx)
                        && let Playback::Project(project) = &this.playback
                        && project.update(cx, |p, cx| p.clear_for_navigation(window, cx))
                    {
                        score.update(cx, |s, cx| s.navigate(event, cx));
                    }
                },
            ),
            Self::subscribe_main(cx, score, window, Self::score_clipboard_command),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, score, event: &timeline::CellEdit, w, cx| {
                    if this.timeline.as_ref() != Some(score)
                        || this.timeline_host(cx) != Some(event.host())
                        || !event.current(score.read(cx), cx)
                    {
                        return;
                    }
                    if this.apply_project_command(event.command(), w, cx) {
                        score.update(cx, |s, cx| event.finish(s, cx));
                    }
                },
            ),
            Self::subscribe_main(cx, score, window, Self::freeze_score_object),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, _, operation: &ProjectOperation, window, cx| {
                    this.project_command(operation.clone().into(), window, cx);
                },
            ),
            Self::subscribe_main(
                cx,
                score,
                window,
                |this, _, request: &super::track_instrument::TrackInstrumentRequest, window, cx| {
                    this.track_instrument_request(request, window, cx);
                },
            ),
            Self::subscribe_panel(
                score,
                panel,
                cx,
                |this, _, request: &timeline::TimingRequest, window, cx| {
                    if let Err(message) = this.apply_timing_request(request, window, cx) {
                        super::files::alert(&message, window, cx);
                    }
                },
            ),
            Self::subscribe_panel(
                score,
                panel,
                cx,
                |this, _, request: &timeline::AutomationRequest, window, cx| {
                    if window.window_handle() != request.host
                        || this.timeline_host(cx) != Some(request.host)
                    {
                        return;
                    }
                    let operation = ProjectOperation::Automation(request.patch.clone());
                    let command = if request.moving {
                        Command::Operation(Box::new(operation), "Move Automation")
                    } else {
                        operation.into()
                    };
                    this.project_command(command, window, cx);
                },
            ),
            Self::subscribe_panel(
                score,
                panel,
                cx,
                |this, timeline, request: &timeline::RangeRequest, window, cx| {
                    if window.window_handle() == request.host
                        && this.timeline_host(cx) == Some(request.host)
                        && !this.effect_editing(cx)
                        && !this.competing_project_draft(cx)
                        && timeline.read(cx).range_request_current(request, window, cx)
                        && this.apply_project_command(
                            ProjectOperation::AutomationRange(request.patch.clone()).into(),
                            window,
                            cx,
                        )
                    {
                        timeline.update(cx, |timeline, cx| {
                            timeline.retain_transformed_range(request, cx)
                        });
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                score,
                window,
                |_this, timeline, _: &timeline::SplitWidthChanged, _, cx| {
                    let width = timeline.read(cx).split_width();
                    crate::window_layout::save_split(
                        crate::window_layout::SplitKey::ScoreMain,
                        Some(width),
                        cx,
                    );
                },
            ),
            Self::observe_main(cx, score, window, |this, _, window, cx| {
                this.sync_native_menu(window, cx);
                cx.notify();
            }),
        ]
    }

    pub(super) fn timeline_host(&self, cx: &App) -> Option<AnyWindowHandle> {
        let id = self
            .pane_for(super::PanelKey::Score, cx)?
            .entity_id()
            .into();
        self.active_panel(id, cx).then(|| self.panel_window(id, cx))
    }

    pub(super) fn score_panel(&self) -> Option<&ScorePanel> {
        self.project_panels.as_ref()?.score_editor.as_ref()
    }

    pub(super) fn score_panel_visible(&self, cx: &App) -> bool {
        self.score_panel().is_some_and(|panel| {
            let rails = self.rails.read(cx);
            let area = rails
                .host(panel.id)
                .map_or_else(|| self.area.clone(), |(_, area)| area);
            rails.active(panel.id).is_some() || visible_tab(area.read(cx), panel.id).is_some()
        })
    }

    pub(super) fn score_panel_in(&self, window: &Window, cx: &App) -> bool {
        self.score_panel().is_some_and(|panel| {
            self.panel_window(panel.id, cx) == window.window_handle()
                && self.score_panel_visible(cx)
        })
    }

    pub(super) fn sync_score_panel(&self, window: &mut Window, cx: &mut App) {
        if let Some(panel) = self.score_panel() {
            self.in_panel_window(panel.id, window, cx, |window, cx| {
                panel.sync_project(window, cx)
            });
        }
    }

    pub(super) fn editors_host_changed(&self, window: &mut Window, cx: &mut App) {
        if let Some(panel) = self.score_panel() {
            self.in_panel_window(panel.id, window, cx, |window, cx| {
                panel
                    .pattern
                    .update(cx, |editor, cx| editor.rehost_inputs(window, cx));
                panel
                    .piano_roll
                    .update(cx, |editor, cx| editor.rehost_inputs(window, cx));
                panel
                    .sound_object
                    .update(cx, |editor, cx| editor.rehost(window, cx));
            });
        }
        self.inspector_host_changed(window, cx);
        self.update_edited(window, cx);
    }

    pub(super) fn score_panel_layout_changed(&self, cx: &mut App) {
        self.orchestra_layout_changed(cx);
        self.mixer_layout_changed(cx);
        self.sync_library_transfers(cx);
        if let Some(panels) = self.library_panels() {
            panels.roll_layout_changed(cx);
        }
        if let Some(timeline) = &self.timeline {
            let host = self.timeline_host(cx);
            timeline.update(cx, |timeline, cx| {
                timeline.automation_host_changed(host, cx)
            });
        }
        if let Some(panel) = self.score_panel() {
            let host = self.panel_window(panel.id, cx);
            panel.pattern.update(cx, |view, cx| view.set_host(host, cx));
            panel
                .piano_roll
                .update(cx, |view, cx| view.set_host(host, cx));
            let visible = self.score_panel_visible(cx);
            panel
                .sound_object
                .update(cx, |editor, cx| editor.set_presentation(host, visible, cx));
            if !visible {
                panel.cancel_preview(cx);
            } else {
                panel
                    .piano_roll
                    .update(cx, |editor, cx| editor.cancel_if_dock_changed(cx));
            }
        }
    }

    pub(super) fn guard_score_editors(&self, cx: &mut App) {
        if let Some(panel) = self.score_panel() {
            let pending = self.property_draft(cx);
            panel
                .pattern
                .update(cx, |editor, cx| editor.set_inspector_pending(pending, cx));
            // A Clips form holds a project revision even when the roll is in
            // another frame. Gate input before starting a second local draft.
            let roll_pending = pending || self.clips_modal.active();
            panel.piano_roll.update(cx, |editor, cx| {
                editor.set_inspector_pending(roll_pending, cx)
            });
            panel
                .sound_object
                .update(cx, |editor, cx| editor.set_inspector_pending(pending, cx));
        }
    }

    pub(super) fn pattern_draft(&self, cx: &App) -> bool {
        self.score_panel()
            .is_some_and(|p| p.pattern.read(cx).has_draft(cx))
    }

    pub(super) fn update_edited(&self, window: &mut Window, cx: &mut App) {
        if let Playback::Project(project) = &self.playback {
            let editor = project.read(cx);
            let edited = self.competing_project_draft(cx)
                || editor.pending(cx)
                || editor.history().is_some_and(|h| h.dirty());
            let title = (!cfg!(target_os = "macos")).then(|| editor.window_title(edited));
            let update = |window: &mut Window, cx: &mut App| {
                window.set_window_edited(edited);
                if let Some(title) = &title
                    && crate::window_frame::title(window, cx).as_ref() != title.as_str()
                {
                    crate::window_frame::set_title(window, cx, title);
                }
            };
            if window.window_handle() == self.main_window {
                update(window, cx);
            } else {
                let _ = self
                    .main_window
                    .update(cx, |_, window, cx| update(window, cx));
            }
        }
    }

    // Grid gestures carry the original document, revision and unique source
    // key. Resolve the enclosing row only against that exact binding.
    fn pattern_operation(&self, patch: PatternGridPatch, cx: &App) -> Option<ProjectOperation> {
        let Playback::Project(project) = &self.playback else {
            return None;
        };
        let editor = project.read(cx);
        let binding = editor.inspected_pattern()?;
        if !editor.can_set_range(cx) || !binding.matches(&patch) {
            return None;
        }
        if let Some(slot) = binding.live_slot {
            return Some(ProjectOperation::BlueLivePatternGrid(
                blue_data::project::BlueLivePatternGridPatch {
                    document: patch.document,
                    revision: patch.revision,
                    slot,
                    target: patch.target,
                    op: patch.op,
                },
            ));
        }
        Some(match &binding.source_row {
            Some(row) => {
                ProjectOperation::PatternSourceGrid(blue_data::project::PatternSourceGridPatch {
                    document: patch.document,
                    revision: patch.revision,
                    row: row.clone(),
                    target: patch.target,
                    op: patch.op,
                })
            }
            None => ProjectOperation::PatternGrid(patch),
        })
    }

    pub(super) fn settle_pattern(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.pattern_draft(cx) {
            return true;
        }
        if self.property_draft(cx) {
            files::alert(
                "Finish or cancel the property edit before committing pattern text.",
                window,
                cx,
            );
            return false;
        }
        let Some(view) = self.score_panel().map(|p| p.pattern.clone()) else {
            return false;
        };
        let patch = match view.read(cx).prepare_draft(cx) {
            Ok(patch) => patch,
            Err(error) => {
                super::drafts::report_draft_error(&error, window, cx);
                return false;
            }
        };
        if let Some(patch) = patch {
            let Some(op) = self.pattern_operation(patch, cx) else {
                return false;
            };
            if !self.run_project_command(op.into(), window, cx) {
                return false;
            }
        }
        if let Some(panel) = self.score_panel() {
            self.in_panel_window(panel.id, window, cx, |window, cx| {
                view.update(cx, |view, cx| view.finish_draft(window, cx));
            });
        }
        true
    }

    pub(super) fn piano_property_draft(&self, cx: &App) -> bool {
        self.score_panel()
            .is_some_and(|p| p.piano_roll.read(cx).has_property_draft(cx))
    }

    pub(super) fn score_editor_draft(&self, cx: &App) -> bool {
        self.pattern_draft(cx) || self.piano_property_draft(cx) || self.sound_object_draft(cx)
    }

    fn piano_property_error(&self, error: String, window: &mut Window, cx: &mut App) {
        let Some(panel) = self.score_panel() else {
            return;
        };
        // The draft can outlive the tab. A blocked command must take the
        // composer back to the field even if Output is currently in front.
        let reveal = window.is_window_active() && !self.project_has_modal(window, cx);
        if !self.score_panel_visible(cx) {
            self.show_panel(panel.id, window, cx);
        }
        self.in_panel_window(panel.id, window, cx, |window, cx| {
            // A floating tab can already be visible behind the initiating
            // frame. Native activation may complete after this update.
            let focus = reveal && !window.has_active_dialog(cx);
            if focus && !window.is_window_active() {
                window.activate_window();
            }
            panel
                .piano_roll
                .update(cx, |v, cx| v.show_property_error(error, focus, window, cx));
        });
    }

    fn settle_piano_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.piano_property_draft(cx) {
            return true;
        }
        let Some(view) = self.score_panel().map(|p| p.piano_roll.clone()) else {
            return false;
        };
        if self.property_draft(cx) {
            self.piano_property_error(
                "Finish or cancel the Score Object Properties edit first.".into(),
                window,
                cx,
            );
            return false;
        }
        let patch = match view.read(cx).prepare_properties(cx) {
            Ok(patch) => patch,
            Err(error) => {
                self.piano_property_error(error, window, cx);
                return false;
            }
        };
        if let Some(change) = patch {
            let Playback::Project(project) = &self.playback else {
                return false;
            };
            let editor = project.read(cx);
            if !editor.can_set_range(cx)
                || !editor.inspected_piano_roll().is_some_and(|binding| {
                    binding.owner == change.owner
                        && binding.document == change.patch.document
                        && binding.revision == change.patch.revision
                        && binding.roll.id == change.patch.target
                })
            {
                return false;
            }
            let project = project.clone();
            let command = change.operation().into();
            if let Some(message) = self.clips_form_conflict(&command) {
                self.piano_property_error(message.into(), window, cx);
                return false;
            }
            if !self.run_project_command(command, window, cx) {
                let error = project.read(cx).message.clone();
                self.piano_property_error(error, window, cx);
                return false;
            }
        }
        if let Some(panel) = self.score_panel() {
            self.in_panel_window(panel.id, window, cx, |window, cx| {
                view.update(cx, |v, cx| v.finish_properties(window, cx));
            });
        }
        true
    }

    pub(super) fn settle_score_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.settle_pattern(window, cx)
            && self.settle_piano_properties(window, cx)
            && self.settle_sound_object(window, cx)
    }
}
