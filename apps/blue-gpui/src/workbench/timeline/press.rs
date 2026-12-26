//! Shared text can advance the revision without changing Score geometry.
//! Other editors own their validation and cancellation. Never publish them
//! from a pointer press or rebase an already prepared command.
use super::*;
use crate::workbench::{EditOwner, files};

impl Timeline {
    pub(super) fn allow_score_press(
        entity: &Entity<Self>,
        owner: &Entity<crate::workbench::Workbench>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !owner.update(cx, |owner, cx| {
            owner.allow_publication(EditOwner::Project, window, cx)
        }) {
            return false;
        }
        let view = entity.read(cx);
        if view.inline_draft_blocked(cx)
            || owner.read(cx).competing_project_draft(cx)
            || !view.header_draft_valid(cx)
            || !view.marker_draft_valid(cx)
        {
            files::alert(
                "Finish the pending edit or press Escape in its field before editing the Score.",
                window,
                cx,
            );
            return false;
        }
        if view.project.read(cx).project_code_composing(cx) {
            files::alert(
                "Finish composing text before editing the Score.",
                window,
                cx,
            );
            return false;
        }
        true
    }

    // Text does not move placements or resize layers. Check the mapping
    // against the new transport before using a hit from the painted frame.
    pub(super) fn matching_press_axis(&self, axis: Axis, window: &Window, cx: &App) -> bool {
        let current = Axis::new(
            self.sections().iter().flat_map(|section| section.layers),
            self.zoom,
            self.project.read(cx).transport(),
        );
        axis.first == current.first
            && axis.interval == current.interval
            && axis.spacing == current.spacing
            && axis.header == self.header_width(window)
    }
}
