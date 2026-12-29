//! What the local control services see of one workbench.
use super::{Playback, Workbench};
use crate::history::ProjectHistory;
use blue_data::project::ProjectDocument;
use blue_host::engine::ScheduledTransport;
use blue_host::mcp::{self, Failure, inspect};
use gpui_kit::{AnyWindowHandle, App, Context, Window};
use serde_json::Value;

impl Workbench {
    pub(crate) fn select_for_control(&self, source: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.retired {
            return;
        }
        if let Playback::Project(editor) = &self.playback
            && editor.read(cx).history().is_some()
        {
            super::midi::activate(cx.entity_id(), editor, &self.player, cx);
            crate::controls::select(cx.weak_entity(), self.main_window, source, cx);
        } else {
            super::midi::deselect(None, cx);
            crate::controls::deselect(cx);
        }
    }

    pub(crate) fn owns_control_frame(&self, window: &Window, cx: &App) -> bool {
        self.frames.owns_content(window, cx)
            || crate::window_content_id(window, cx)
                .is_some_and(|id| self.effects.contains(window.window_handle(), id))
            || self.owns_track_window(window, cx)
    }

    pub(crate) fn control_frames(&self) -> Vec<AnyWindowHandle> {
        self.frames
            .control_windows()
            .chain(self.effects.control_windows())
            .chain(self.track_editors.control_windows())
            .collect()
    }

    // Only canonical data enters inspection. Never flush a draft.
    pub(crate) fn control_inspect(&self, query: &mcp::Query, cx: &App) -> Result<Value, Failure> {
        if *query == mcp::Query::EngineStatus {
            return Ok(self.control_engine_status(cx));
        }
        let Playback::Project(editor) = &self.playback else {
            return Err(inspect::no_project());
        };
        let editor = editor.read(cx);
        let history = editor.history().ok_or_else(inspect::no_project)?;
        let project = inspect::Snapshot {
            document: history.document(),
            state_id: state_id(history),
            path: editor.path(),
            dirty: history.dirty(),
        };
        match query {
            mcp::Query::ProjectSummary => inspect::summary(&project),
            mcp::Query::Instruments => inspect::instruments(&project),
            mcp::Query::Instrument(id) => inspect::instrument(&project, id),
            mcp::Query::ScoreObjects(query) => inspect::score_objects(&project, query),
            mcp::Query::Csd | mcp::Query::EngineStatus | mcp::Query::Change(_) => {
                Err(inspect::no_project())
            }
        }
    }

    /// A copy of the committed document and its receipt, to compile elsewhere.
    pub(crate) fn control_document(&self, cx: &App) -> Option<(ProjectDocument, Value)> {
        let Playback::Project(editor) = &self.playback else {
            return None;
        };
        let history = editor.read(cx).history()?;
        let document = history.document();
        Some((
            document.clone(),
            inspect::receipt(document, &state_id(history)),
        ))
    }

    fn control_engine_status(&self, cx: &App) -> Value {
        let player = self.player.read(cx);
        let playback = match player
            .clips_status()
            .and_then(|status| status.state.as_ref())
        {
            Some(state) => match state.transport {
                ScheduledTransport::Playing | ScheduledTransport::Draining => "playing",
                ScheduledTransport::Paused => "paused",
                ScheduledTransport::Parked | ScheduledTransport::Completed => "stopped",
            },
            None if player.active() && !player.preparing() => "playing",
            None => "stopped",
        };
        let document = self
            .control_document_id(cx)
            .filter(|_| playback != "stopped");
        inspect::engine_status(
            player.active() && !player.preparing(),
            playback,
            document.as_deref(),
        )
    }

    pub(crate) fn control_document_id(&self, cx: &App) -> Option<String> {
        let Playback::Project(editor) = &self.playback else {
            return None;
        };
        let history = editor.read(cx).history()?;
        Some(history.document().document_id().to_string())
    }
}

pub(super) fn state_id(history: &ProjectHistory) -> String {
    format!(
        "{}:{}",
        history.document().document_id(),
        history.applied_entry_id()
    )
}
