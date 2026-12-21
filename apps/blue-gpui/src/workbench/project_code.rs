//! The three on-demand project editors use the shared ProjectEditor draft.
//! Docking changes their host and focus without replacing the text buffers.
use crate::{
    panels::CodeViewport,
    project::{DraftReplaced, ProjectEditor},
    style::{palette, unit},
};
use blue_data::project::ProjectCodeField;
use gpui_kit::{component::input::EditorState, *};

pub(super) struct ProjectCodePane {
    field: ProjectCodeField,
    project: Entity<ProjectEditor>,
    player: Entity<crate::engine::Player>,
    evaluation: Option<super::evaluation::Pending>,
    input: Option<Entity<EditorState>>,
    viewport: CodeViewport,
    _draft: Subscription,
}

impl ProjectCodePane {
    pub(super) fn new(
        project: &Entity<ProjectEditor>,
        player: &Entity<crate::engine::Player>,
        field: ProjectCodeField,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = project.read(cx).project_code_editor(field).cloned();
        let draft = cx.subscribe(project, |this, project, _: &DraftReplaced, cx| {
            let next = project.read(cx).project_code_editor(this.field).cloned();
            if this.input != next {
                this.evaluation = None;
                this.input = next;
                cx.notify();
            }
        });
        Self {
            field,
            project: project.clone(),
            player: player.clone(),
            evaluation: None,
            input,
            viewport: Default::default(),
            _draft: draft,
        }
    }
}

impl Render for ProjectCodePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (selector, label) = match self.field {
            ProjectCodeField::Tables => ("project-code-tables", "Tables editor"),
            ProjectCodeField::GlobalOrchestra => (
                "project-code-global-orchestra",
                "Global Orchestra Csound editor",
            ),
            ProjectCodeField::GlobalScore => {
                ("project-code-global-score", "Global Score Csound editor")
            }
        };
        let layout = div()
            .debug_selector(move || selector.into())
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(unit(8.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(crate::style::palette::CODE_BACKGROUND));
        let layout = if self.field == ProjectCodeField::Tables {
            layout
        } else {
            layout
                .key_context("CsoundEvaluation")
                .on_action(cx.listener(|pane, _: &crate::EvaluateCsound, window, cx| {
                    use blue_host::engine::EvaluationLanguage;
                    let Some(input) = &pane.input else { return };
                    if pane.project.read(cx).project_code_editor(pane.field) != Some(input) {
                        return;
                    }
                    let language = match pane.field {
                        ProjectCodeField::GlobalOrchestra => EvaluationLanguage::Orchestra,
                        ProjectCodeField::GlobalScore => EvaluationLanguage::Score,
                        ProjectCodeField::Tables => return,
                    };
                    super::evaluation::submit(
                        &mut pane.evaluation,
                        input,
                        language,
                        &pane.project,
                        &pane.player,
                        window,
                        cx,
                    );
                }))
        };
        if let Some(input) = &self.input {
            layout
                .py(unit(12.))
                .child(self.viewport.element_with(input, label, |editor| {
                    editor
                        .appearance(false)
                        .bg(rgb(crate::style::palette::CODE_BACKGROUND))
                        .line_height(unit(18.2))
                }))
        } else {
            layout
                .items_center()
                .justify_center()
                .text_color(rgb(palette::MUTED))
                .text_size(unit(13.))
                .child("No project loaded")
        }
    }
}
