//! The bottom dock can outlive its current selection. Text requests are
//! checked while the original buffer and placement are still current.
use super::{
    Pane, PaneActivity, PaneFocus, Playback, ProjectEditor, ProjectOperation, ScoreEditor,
    Workbench, files, pane,
    pattern_editor::{PatternEditor, PatternTextRequest},
    piano_roll::{NoteMoveRequest, PianoRollEditor},
};
use blue_data::project::PatternGridPatch;
use gpui_kit::{
    component::dock::{DockPlacement, PaneRef, PanelId},
    *,
};

pub(super) struct ScorePanel {
    pub(super) id: PanelId,
    pub(super) pattern: Entity<PatternEditor>,
    pub(super) piano_roll: Entity<PianoRollEditor>,
}

impl ScorePanel {
    pub(super) fn install(
        project: &Entity<ProjectEditor>,
        bottom: &mut Vec<Entity<Pane>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let pattern = cx.new(|cx| PatternEditor::new(project.clone(), window, cx));
        let piano_roll = cx.new(|cx| PianoRollEditor::new(project.clone(), window, cx));
        let editor =
            cx.new(|cx| ScoreEditor::new(project.clone(), pattern.clone(), piano_roll.clone(), cx));
        let tab = pane("Score Object Editor", editor, PaneFocus::TrackContainer, cx);
        let id = tab.entity_id().into();
        subscriptions.push(cx.subscribe_in(
            &piano_roll,
            window,
            |this, view, request: &NoteMoveRequest, window, cx| {
                if this.score_panel_visible(cx)
                    && let Some(patch) = view.read(cx).current_move(request, cx)
                {
                    this.project_command(ProjectOperation::PianoRoll(patch).into(), window, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &pattern,
            window,
            |this, _, patch: &PatternGridPatch, window, cx| {
                if this.score_panel_visible(cx) && this.pattern_current(patch, cx) {
                    this.project_command(
                        ProjectOperation::PatternGrid(patch.clone()).into(),
                        window,
                        cx,
                    );
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &pattern,
            window,
            |this, view, request: &PatternTextRequest, window, cx| {
                if Workbench::owns_window(window, cx)
                    && this.score_panel_visible(cx)
                    && view.read(cx).request_is_current(request, cx)
                    && this.settle_pattern(window, cx)
                {
                    // A row command can follow a synchronous text commit.
                    // Accept only the editor's fresh, revalidated placement.
                    if let Some(patch) =
                        view.update(cx, |v, cx| v.accept_text_request(request, window, cx))
                        && this.pattern_current(&patch, cx)
                    {
                        this.project_command(
                            ProjectOperation::PatternGrid(patch).into(),
                            window,
                            cx,
                        );
                    }
                }
            },
        ));
        let mut was_dirty = false;
        subscriptions.push(
            cx.observe_in(&pattern, window, move |this, view, window, cx| {
                let dirty = view.read(cx).has_draft(cx);
                if dirty != was_dirty && Workbench::owns_window(window, cx) {
                    was_dirty = dirty;
                    this.update_edited(window, cx);
                    cx.notify();
                }
            }),
        );
        subscriptions.push(cx.subscribe_in(
            &tab,
            window,
            |this, _, activity: &PaneActivity, w, cx| {
                if !activity.0 && Workbench::owns_window(w, cx) {
                    this.settle_pattern(w, cx);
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
    }
}

impl Workbench {
    pub(super) fn score_panel(&self) -> Option<&ScorePanel> {
        self.project_panels.as_ref()?.score_editor.as_ref()
    }

    // PaneActivity arrives after the layout mutation. Check the live tab
    // before publishing a queued request, even when the user moved its pane.
    fn score_panel_visible(&self, cx: &App) -> bool {
        let Some(panel) = self.score_panel() else {
            return false;
        };
        let area = self.area.read(cx);
        self.groups.iter().any(|(placement, _)| {
            if (*placement == DockPlacement::Center || area.is_dock_open(*placement))
                && let Some(tree) = area.layout(*placement)
                && let Some(node) = tree.find_panel_node(panel.id)
                && area.zoomed_group().is_none_or(|group| group == node)
                && let Some(PaneRef::Tabs { panels, active_ix }) =
                    tree.find_node(node).map(|n| n.kind())
            {
                panels.get(active_ix) == Some(&panel.id)
            } else {
                false
            }
        })
    }

    pub(super) fn guard_score_editors(&self, cx: &mut App) {
        if let Some(panel) = self.score_panel() {
            let pending = self.property_draft(cx);
            panel
                .pattern
                .update(cx, |editor, cx| editor.set_inspector_pending(pending, cx));
            panel
                .piano_roll
                .update(cx, |editor, cx| editor.set_inspector_pending(pending, cx));
        }
    }

    pub(super) fn pattern_draft(&self, cx: &App) -> bool {
        self.score_panel()
            .is_some_and(|p| p.pattern.read(cx).has_draft(cx))
    }

    pub(super) fn update_edited(&self, window: &mut Window, cx: &App) {
        if let Playback::Project(project) = &self.playback {
            let editor = project.read(cx);
            window.set_window_edited(
                self.pattern_draft(cx)
                    || editor.pending(cx)
                    || editor.history().is_some_and(|h| h.dirty()),
            );
        }
    }

    fn pattern_current(&self, patch: &PatternGridPatch, cx: &App) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let editor = project.read(cx);
        editor.can_set_range(cx) && editor.inspected_pattern().is_some_and(|b| b.matches(patch))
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
                files::alert(&error, window, cx);
                return false;
            }
        };
        if let Some(patch) = patch
            && (!self.pattern_current(&patch, cx)
                || !self.run_project_command(
                    ProjectOperation::PatternGrid(patch).into(),
                    window,
                    cx,
                ))
        {
            return false;
        }
        view.update(cx, |view, cx| view.finish_draft(window, cx));
        true
    }

    pub(super) fn settle_editor_drafts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.settle_pattern(window, cx) && self.settle_properties(window, cx)
    }
}
