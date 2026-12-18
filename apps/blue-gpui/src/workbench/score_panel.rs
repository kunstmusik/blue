//! The bottom dock can outlive its current selection. Text requests are
//! checked while the original buffer and placement are still current.
use super::{
    Pane, PaneActivity, PaneFocus, Playback, ProjectEditor, ProjectOperation, ScoreEditor,
    Workbench, files, pane,
    pattern_editor::{PatternEditor, PatternTextRequest},
};
use blue_data::project::PatternGridPatch;
use gpui_kit::{component::dock::PanelId, *};

pub(super) struct ScorePanel {
    pub(super) id: PanelId,
    pub(super) active: bool,
    pub(super) pattern: Entity<PatternEditor>,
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
        let editor = cx.new(|cx| ScoreEditor::new(project.clone(), pattern.clone(), cx));
        let tab = pane("Score Object Editor", editor, PaneFocus::TrackContainer, cx);
        let id = tab.entity_id().into();
        subscriptions.push(cx.subscribe_in(
            &pattern,
            window,
            |this, _, patch: &PatternGridPatch, window, cx| {
                if this.score_panel().is_some_and(|p| p.active) && this.pattern_current(patch, cx) {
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
                    && this.score_panel().is_some_and(|p| p.active)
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
                if let Some(panel) = this
                    .project_panels
                    .as_mut()
                    .and_then(|p| p.score_editor.as_mut())
                {
                    panel.active = activity.0;
                    if !activity.0 {
                        panel.pattern.update(cx, |p, cx| p.cancel(cx));
                    }
                }
            },
        ));
        bottom.push(tab);
        Self {
            id,
            active: false,
            pattern,
        }
    }
}

impl Workbench {
    fn score_panel(&self) -> Option<&ScorePanel> {
        self.project_panels.as_ref()?.score_editor.as_ref()
    }

    pub(super) fn guard_pattern_fields(&self, cx: &mut App) {
        if let Some(panel) = self.score_panel() {
            let pending = self.property_draft(cx);
            panel
                .pattern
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
