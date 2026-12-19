//! Field controls may follow a valid pending edit. Only retarget across
//! synchronous text settlement on the same bound roll.
use super::super::{
    ProjectOperation, Workbench,
    piano_roll::{PianoFieldRequest, PianoRollEditor},
};
use gpui_kit::*;

impl Workbench {
    pub(super) fn request_field(
        &mut self,
        view: &Entity<PianoRollEditor>,
        request: &PianoFieldRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking
            || !Self::owns_window(window, cx)
            || !self.score_panel_visible(cx)
            || !self.score_panel().is_some_and(|p| p.piano_roll == *view)
            || !view.read(cx).field_request_is_current(request, cx)
            || !self.settle_piano_properties(window, cx)
        {
            return;
        }
        if request.opens_type_menu() {
            view.update(cx, |v, cx| {
                v.open_field_type_after_settlement(request, window, cx)
            });
        } else if request.steps_field() {
            view.update(cx, |v, cx| {
                v.step_field_after_settlement(request, window, cx)
            });
        } else if let Some(patch) = view.read(cx).field_patch_after_settlement(request, cx) {
            self.project_command(ProjectOperation::PianoRoll(patch).into(), window, cx);
        }
    }
}
