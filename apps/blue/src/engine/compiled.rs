//! What the running pass was compiled from, and whether an edit waits for the
//! next one. A parked Project Audio session is compiled again only if it does.
use super::Player;
use blue_data::project::{HistoryState, ProjectDocument, Transport};
use std::path::{Path, PathBuf};

pub(super) struct Compiled {
    document: String,
    state: HistoryState,
    /// `None` for a stand-in pass, which no folder moves.
    directory: Option<Option<PathBuf>>,
    waits: bool,
    // A deferred history edit can settle independently when a body-only
    // Undo returns to the compiled savepoint. Other obligations survive.
    project_wait: bool,
    /// A pending shared-launcher layout can settle independently of
    /// changes that still require another compilation.
    layout_wait: bool,
    /// The range and tempo that the pass runs on.
    transport: Option<Transport>,
    /// Something history can't see, such as repaired media, has changed.
    outside: bool,
}

impl Compiled {
    pub(super) fn new(document: &str, state: &HistoryState, directory: Option<&Path>) -> Self {
        Self {
            document: document.to_owned(),
            state: state.clone(),
            directory: Some(directory.map(Path::to_owned)),
            waits: false,
            project_wait: false,
            layout_wait: false,
            transport: None,
            outside: false,
        }
    }

    #[cfg(test)]
    pub(super) fn stand_in(document: &str, state: &HistoryState) -> Self {
        Self {
            directory: None,
            ..Self::new(document, state, None)
        }
    }

    fn matches(&self, document: &ProjectDocument) -> bool {
        !self.outside
            && self.document == document.document_id()
            && self.state == document.history_state()
    }
}

impl Player {
    /// The range and tempo of the sounding pass, which may no longer be the
    /// project's. Elapsed time and engine beats are read on these.
    pub(crate) fn pass_transport(&self) -> Option<&Transport> {
        (self.audition_transport()).or_else(|| self.compiled.as_ref()?.transport.as_ref())
    }

    /// Where the sounding pass is on the Score. `project` is only read for a
    /// pass without its own range and tempo.
    pub(crate) fn score_beat(&self, project: &Transport) -> Option<f64> {
        self.shared_score_beat().or_else(|| {
            let pass = self.pass_transport().unwrap_or(project);
            Some(pass.bounded_playhead(self.elapsed()?).0)
        })
    }

    /// The Score pass just started was compiled from `document`.
    pub(crate) fn keep_transport(&mut self, document: &ProjectDocument) {
        if let Some(compiled) = &mut self.compiled {
            compiled.transport = document.transport();
        }
    }

    /// Whether the pass plays `document` again, as before any edit or after
    /// undoing back to it. Nothing waits then.
    pub(super) fn settle_compiled(&mut self, document: &ProjectDocument) -> bool {
        let Some(compiled) = self.compiled.as_mut().filter(|c| c.matches(document)) else {
            return false;
        };
        compiled.waits = false;
        compiled.project_wait = false;
        compiled.layout_wait = false;
        true
    }

    pub(super) fn settle_project_wait(&mut self, document: &ProjectDocument) {
        if let Some(compiled) = self.compiled.as_mut().filter(|c| c.matches(document)) {
            compiled.project_wait = false;
        }
    }

    pub(super) fn mark_project_waiting(&mut self) {
        if let Some(compiled) = &mut self.compiled {
            compiled.project_wait = true;
        }
    }

    pub(super) fn mark_layout_waiting(&mut self) {
        if let Some(compiled) = &mut self.compiled {
            compiled.layout_wait = true;
        }
    }

    pub(super) fn settle_layout(&mut self) {
        if let Some(compiled) = &mut self.compiled
            && std::mem::take(&mut compiled.layout_wait)
            && !compiled.waits
            && !compiled.project_wait
        {
            self.retract_deferred();
        }
    }

    pub(super) fn mark_waiting(&mut self) {
        if let Some(compiled) = &mut self.compiled {
            compiled.waits = true;
        }
    }

    /// Whether another pass would sound different: an edit waits, or the
    /// project has moved from the folder that its paths were resolved in.
    pub(crate) fn out_of_date(&self, directory: Option<&Path>) -> bool {
        self.clips_waiting()
            || self.shared_body_waiting()
            || (self.compiled.as_ref()).is_some_and(|c| {
                c.waits
                    || c.project_wait
                    || c.layout_wait
                    || c.directory
                        .as_ref()
                        .is_some_and(|d| d.as_deref() != directory)
            })
    }

    pub(super) fn compiled_waits(&self) -> bool {
        self.compiled
            .as_ref()
            .is_some_and(|c| c.waits || c.project_wait || c.layout_wait)
    }

    /// Media was repaired in place, under the same project revision.
    pub(crate) fn media_repaired(&mut self) {
        if let Some(pass) = &mut self.score {
            if let Some(startup) = &pass.startup {
                startup.close();
            }
            pass.repaired = true;
        }
        if let Some(compiled) = &mut self.compiled {
            compiled.outside = true;
            self.note_deferred();
        }
    }
}
