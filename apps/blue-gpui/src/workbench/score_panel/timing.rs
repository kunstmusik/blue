//! Timing commands may follow a valid note-template or Properties draft.
use super::super::{
    ProjectOperation, Workbench,
    piano_roll::{PianoRollEditor, PianoTimingRequest},
};
use gpui_kit::*;

impl Workbench {
    pub(super) fn request_piano_timing(
        &mut self,
        view: &Entity<PianoRollEditor>,
        request: &PianoTimingRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking
            || !Self::owns_window(window, cx)
            || !self.score_panel_visible(cx)
            || !self
                .score_panel()
                .is_some_and(|panel| panel.piano_roll == *view)
            || !view.read(cx).timing_request_is_current(request, cx)
            || !self.settle_timeline_edits(window, cx)
        {
            return;
        }
        if let Some(patch) = view.update(cx, |editor, cx| {
            editor.timing_after_settlement(request, window, cx)
        }) {
            self.project_command(ProjectOperation::PianoRoll(patch).into(), window, cx);
        }
    }
}
