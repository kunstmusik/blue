//! Shared text can advance the revision without changing Score geometry.
//! Other editors own their validation and cancellation. Never publish them
//! from a pointer press or rebase an already prepared command.
use super::*;
use crate::workbench::{EditOwner, files};

impl Timeline {
    pub(super) fn audition_capture(
        &self,
        canvas: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        canvas.when_some(self.painted_audition.clone(), |canvas, run| {
            canvas.capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                this.interrupt_audition(&run, window, cx);
            }))
        })
    }

    // Do not prevent default, move focus or consume the gesture. The same
    // mouse down still belongs to the object or background beneath it.
    pub(super) fn interrupt_audition(
        &self,
        painted: &Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || !self.curve_host(window, cx) {
            return;
        }
        self.player.update(cx, |player, cx| {
            if player
                .standalone_audition()
                .is_some_and(|run| Arc::ptr_eq(painted, &run))
            {
                player.stop();
                cx.notify();
            }
        });
    }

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
