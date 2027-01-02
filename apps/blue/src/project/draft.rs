//! A single shared draft captures the project code, score, assignment and title
//! against the same document revision. All confirmations check the live buffers.
mod code;
mod instrument;
use code::CodeDraft;
pub(crate) use instrument::InstrumentTab;
pub(super) use instrument::InstrumentTabs;

use super::{ProjectEditor, ScoreTarget};
use blue_data::project::{
    EditError, ProjectCodeField, ProjectCodePatch, ProjectEdit, ProjectOperation, ProjectPatch,
    StructureChange,
};
use gpui_kit::{
    component::input::{EditorState, InputEvent, Rope, TabSize},
    *,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(PartialEq)]
struct Values {
    title: Rope,
    score: Rope,
    code: [Rope; 3],
    instrument: [Option<Rope>; InstrumentTab::EDITABLE.len()],
    tracks: Vec<(String, Vec<Option<Rope>>)>,
}

pub(crate) struct EditSnapshot {
    id: u64,
    revision: u64,
    values: Option<Values>,
}

pub(crate) enum Target {
    Score(String),
    Scores(Vec<String>),
    Object(blue_data::project::PlacementKey),
    PatternSource(String, blue_data::project::PlacementKey),
    BinRoll(blue_data::project::ClipsSlot, String),
    LiveCell(blue_data::project::BlueLiveSlot, String),
    TrackClip(String),
    Instrument(String),
}

pub(crate) struct Selection {
    pub target: Target,
    pub origin: Option<AnyWindowHandle>,
    revision: u64,
    values: Option<Values>,
}
impl EventEmitter<Selection> for ProjectEditor {}

#[derive(Clone)]
pub(crate) struct TextChanged {
    pub source: Entity<EditorState>,
    pub revision: u64,
    pub blurred: bool,
}
impl EventEmitter<TextChanged> for ProjectEditor {}

pub(crate) struct Draft {
    pub(super) base: ProjectPatch,
    announced_pending: bool,
    // Undo can restore the exact baseline while leaving a local Redo.
    score_local_history: bool,
    _subscriptions: Vec<Subscription>,
    pub(crate) title: Entity<EditorState>,
    pub(crate) score: Entity<EditorState>,
    code: CodeDraft,
    pub(crate) body: Option<Entity<EditorState>>,
    always_on: Option<Entity<EditorState>>,
    global_orc: Option<Entity<EditorState>>,
    global_sco: Option<Entity<EditorState>>,
    comments: Option<Entity<EditorState>>,
    instrument_id: Option<String>,
    tracks: BTreeMap<String, instrument::TrackDraft>,
}

impl Draft {
    fn editors(&self) -> impl Iterator<Item = &Entity<EditorState>> {
        [&self.title, &self.score]
            .into_iter()
            .chain(self.code.editors())
            .chain(
                InstrumentTab::EDITABLE
                    .into_iter()
                    .filter_map(|tab| self.instrument_editor(tab)),
            )
            .chain(
                self.tracks
                    .values()
                    .flat_map(|track| track.editors.iter().flatten()),
            )
    }

    pub(super) fn code_changes(&self, cx: &App) -> Vec<ProjectCodePatch> {
        self.code.changes(&self.base, cx)
    }

    fn instrument_pending_except(&self, except: Option<InstrumentTab>, cx: &App) -> bool {
        let Some(baseline) = &self.base.edit.instrument else {
            return false;
        };
        InstrumentTab::EDITABLE
            .into_iter()
            .filter(|tab| Some(*tab) != except)
            .any(|tab| {
                let current = self
                    .instrument_editor(tab)
                    .map(|editor| editor.read(cx).text());
                match (current, tab.value(baseline)) {
                    (Some(current), Some(saved)) => current != saved,
                    (None, None) => false,
                    _ => true,
                }
            })
    }
}

fn code_editor(window: &mut Window, cx: &mut Context<EditorState>) -> EditorState {
    EditorState::new(window, cx)
        .language(crate::csound::LANGUAGE)
        .line_number(true)
        .indent_guides(true)
        .folding(true)
        .soft_wrap(false)
        .tab_size(TabSize {
            tab_size: 4,
            hard_tabs: false,
        })
}

fn code_buffer(text: &str, window: &mut Window, cx: &mut App) -> Entity<EditorState> {
    cx.new(|cx| code_editor(window, cx).default_value(text.to_owned()))
}

// The published group now belongs exclusively to ProjectHistory. Kit's
// silent reset clears both local stacks. Preserve the live input's focus,
// selection and scroll, including in a detached pane.
fn reset_published_history(
    input: &Entity<EditorState>,
    text: &str,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |e, cx| {
        let selection = e.selections();
        let offset = e.scroll_offset();
        // Kit treats even identical text as a whole-document replacement.
        let folded = e
            .display_map()
            .folded_ranges()
            .iter()
            .map(|range| range.start_line)
            .collect::<Vec<_>>();
        e.set_value(text.to_owned(), window, cx);
        if !folded.is_empty() {
            e.set_initial_folded_lines(folded, cx);
        }
        e.set_selections(selection, cx);
        e.set_scroll_offset(offset, cx);
    });
}

fn score_buffer(
    previous: Option<&Draft>,
    score_id: Option<&str>,
    original: &str,
    typing: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EditorState> {
    // Only an idle commit may retain the active typing session across a
    // changed baseline. Other commits carry the selection and scroll forward.
    let current = previous.filter(|d| {
        d.base.target.as_deref() == score_id && d.score.read(cx).value().as_ref() == original
    });
    match current {
        Some(d)
            if !d.score_local_history && d.base.edit.score_text.as_deref() == Some(original) =>
        {
            d.score.clone()
        }
        Some(d) if typing => {
            reset_published_history(&d.score, original, window, cx);
            d.score.clone()
        }
        Some(d) => {
            let old = d.score.read(cx);
            let selection = old.selections();
            let offset = old.scroll_offset();
            let editor = code_buffer(original, window, cx);
            editor.update(cx, |e, cx| {
                e.set_selections(selection, cx);
                e.set_scroll_offset(offset, cx);
            });
            editor
        }
        None => code_buffer(original, window, cx),
    }
}

impl ProjectEditor {
    pub fn reset_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.build_draft(None, None, false, window, cx);
    }

    pub(super) fn refresh_text_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.build_draft(None, None, true, window, cx);
    }

    pub(super) fn reset_replaced_instrument(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.build_draft(None, Some(target), false, window, cx);
    }

    pub(crate) fn project_code_editor(
        &self,
        field: ProjectCodeField,
    ) -> Option<&Entity<EditorState>> {
        Some(self.draft.as_ref()?.code.editor(field))
    }

    pub(crate) fn project_code_composing(&self, cx: &App) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|draft| draft.editors().any(|editor| editor.read(cx).is_composing()))
    }

    pub(crate) fn selected_instrument(&self) -> Option<&str> {
        self.draft.as_ref()?.instrument_id.as_deref()
    }

    fn build_draft(
        &mut self,
        next: Option<&Target>,
        replaced_instrument: Option<&str>,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(h) = self.history() else { return };
        let target = match next {
            Some(Target::Score(id)) => {
                let Some(target) = self.session.targets.iter().find(|score| score.id == *id) else {
                    return;
                };
                Some(target)
            }
            _ => self
                .selected_phrase()
                .map(|(_, score)| score)
                .or_else(|| self.session.targets.first()),
        };
        let score_id = target.map(|score| score.id.as_str());
        let instrument_id = match next {
            Some(Target::Instrument(id)) => Some(id.as_str()),
            _ => self
                .selected_instrument()
                .filter(|id| self.instruments().iter().any(|i| i.id == *id))
                .or_else(|| self.instruments().first().map(|i| i.id.as_str())),
        };
        let instrument = self
            .instruments()
            .iter()
            .find(|i| Some(i.id.as_str()) == instrument_id);
        if instrument_id.is_some() != instrument.is_some() {
            return;
        }
        let original = target.map_or("", |t| t.text.as_str());
        let instrument_id = instrument.map(|i| i.id.clone());
        let instrument_edit = instrument.and_then(instrument::edit_of);
        let title_text = h.document().project().unwrap().view().title;
        let previous = self.draft.as_deref();
        let title = previous
            .filter(|draft| {
                (typing || draft.base.edit.title.as_deref() == Some(title_text))
                    && draft.title.read(cx).value().as_ref() == title_text
            })
            .map(|draft| {
                if draft.base.edit.title.as_deref() != Some(title_text) {
                    reset_published_history(&draft.title, title_text, window, cx);
                }
                draft.title.clone()
            })
            .unwrap_or_else(|| {
                cx.new(|cx| {
                    EditorState::new(window, cx)
                        .line_number(false)
                        .folding(false)
                        .indent_guides(false)
                        .default_value(title_text.to_owned())
                })
            });
        let score = score_buffer(previous, score_id, original, typing, window, cx);
        let code = CodeDraft::new(
            previous.map(|draft| &draft.code),
            h.document(),
            cx.weak_entity(),
            window,
            cx,
        );
        // Replacement can preserve the key and identical field text. Old
        // input handles and local undo belong to the prior instrument.
        let retained_instrument = previous.filter(|draft| {
            replaced_instrument.is_none_or(|target| draft.instrument_id.as_deref() != Some(target))
        });
        let retained_editors = retained_instrument
            .map(|draft| InstrumentTab::EDITABLE.map(|tab| draft.instrument_editor(tab).cloned()));
        let [body, always_on, global_orc, global_sco, comments] = instrument::buffers(
            retained_instrument
                .and_then(|draft| draft.base.edit.instrument.as_ref())
                .zip(retained_editors.as_ref()),
            instrument_edit.as_ref(),
            instrument.map(|item| item.kind),
            cx.weak_entity(),
            window,
            cx,
        );
        let mut tracks = BTreeMap::new();
        let mut replaced = Vec::new();
        for target in self.open_tracks.clone() {
            let kept = previous.and_then(|draft| draft.tracks.get(&target));
            if let Some(track) = instrument::track_draft(self, &target, kept, window, cx) {
                let builder = track.row.always_on.is_some();
                if kept.is_none_or(|kept| !kept.same_instrument(&track)) {
                    replaced.push((target.clone(), builder));
                }
                tracks.insert(target, track);
            }
        }
        let Some(h) = self.history() else { return };
        let previous = self.draft.as_deref();
        let base = h.document().patch(
            target.map(|s| s.id.clone()),
            ProjectEdit {
                title: Some(title_text.into()),
                score_text: Some(original.into()),
                instrument: instrument_edit,
            },
        );
        let mut draft = Draft {
            base,
            title,
            score,
            code,
            body,
            always_on,
            global_orc,
            global_sco,
            comments,
            instrument_id,
            tracks,
            announced_pending: false,
            score_local_history: false,
            _subscriptions: Vec::new(),
        };
        draft._subscriptions = draft
            .editors()
            .map(|editor| Self::watch_buffer(editor, cx))
            .collect();
        for (target, builder) in replaced {
            self.track_tabs
                .entry(target)
                .or_default()
                .reset_content(builder);
        }
        let previous_tab = self.instrument_tab();
        let builder = draft.always_on.is_some();
        if previous.is_some_and(|previous| previous.always_on.is_some()) != builder {
            self.instrument_tabs.reset_content(builder);
        }
        if !typing && let Some(previous) = previous {
            // A retained buffer can still show suggestions for a renamed UDO,
            // including when its frame did not dispatch the project command.
            previous
                .code
                .editor(ProjectCodeField::GlobalOrchestra)
                .update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
            if let Some(input) = previous.instrument_editor(previous_tab) {
                input.update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
            }
            for input in previous
                .tracks
                .values()
                .flat_map(|t| t.editors.iter().flatten())
            {
                input.update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
            }
            let focus = if previous.title.focus_handle(cx).is_focused(window) {
                Some(&draft.title)
            } else if previous.score.focus_handle(cx).is_focused(window) {
                if draft.base.target.is_none() {
                    window.blur(cx);
                }
                draft.base.target.as_ref().map(|_| &draft.score)
            } else if previous
                .instrument_editor(previous_tab)
                .is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
            {
                let editor = draft.instrument_editor(self.instrument_tab());
                if editor.is_none() {
                    window.blur(cx);
                }
                editor
            } else {
                previous.code.focus_replacement(&draft.code, window, cx)
            };
            if let Some(editor) = focus {
                editor.update(cx, |e, cx| e.focus(window, cx));
            }
        }
        self.revision += 1;
        self.draft = Some(Box::new(draft));
        cx.emit(super::DraftReplaced);
        cx.notify();
    }

    fn watch_buffer(editor: &Entity<EditorState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(editor, |this, source, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change | InputEvent::Blur)
                || !this
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.editors().any(|editor| editor == &source))
            {
                return;
            }
            if matches!(event, InputEvent::Change) {
                // Keep prompt replies revision-bound even while the draft
                // stays dirty. The buffer paints its own intermediate text.
                this.revision += 1;
                if let Some(draft) = &mut this.draft
                    && draft.score == source
                {
                    draft.score_local_history = true;
                }
                let pending = this.pending(cx);
                if let Some(draft) = &mut this.draft
                    && draft.announced_pending != pending
                {
                    draft.announced_pending = pending;
                    cx.notify();
                }
            }
            cx.emit(TextChanged {
                source,
                revision: this.revision,
                blurred: matches!(event, InputEvent::Blur),
            });
        })
    }

    /// Keep buffers for one Track instrument until its editor closes. Leaves
    /// every other draft as it is.
    pub(crate) fn open_track_instrument(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(track) = instrument::track_draft(self, target, None, window, cx) else {
            return false;
        };
        let subscriptions: Vec<_> = track
            .editors
            .iter()
            .flatten()
            .map(|editor| Self::watch_buffer(editor, cx))
            .collect();
        let builder = track.row.always_on.is_some();
        let Some(draft) = &mut self.draft else {
            return false;
        };
        draft._subscriptions.extend(subscriptions);
        draft.tracks.insert(target.to_owned(), track);
        self.open_tracks.insert(target.to_owned());
        self.track_tabs
            .entry(target.to_owned())
            .or_default()
            .reset_content(builder);
        true
    }

    /// Drop a closed editor's buffers along with any text not applied.
    pub(crate) fn close_track_instrument(&mut self, target: &str, cx: &mut Context<Self>) {
        self.open_tracks.remove(target);
        self.track_tabs.remove(target);
        if let Some(draft) = &mut self.draft
            && draft.tracks.remove(target).is_some()
        {
            let pending = self.pending(cx);
            if let Some(draft) = &mut self.draft {
                draft.announced_pending = pending;
            }
            self.revision += 1;
            cx.notify();
        }
    }

    /// A library copy of a Track instrument with the text its editor shows,
    /// applied or not.
    pub(crate) fn track_instrument_copy(
        &self,
        target: &str,
        cx: &App,
    ) -> Result<String, EditError> {
        let Some(history) = self.history() else {
            return Err(EditError::MissingInstrumentTarget);
        };
        let shown = self
            .draft
            .as_ref()
            .and_then(|draft| draft.tracks.get(target))
            .and_then(|track| track.change(cx));
        let Some((_, instrument)) = shown else {
            return Ok(history
                .document()
                .copy_library_instrument(target)?
                .xml()
                .to_owned());
        };
        let mut document = history.document().clone();
        let patch = document.patch(
            None,
            ProjectEdit {
                instrument: Some(instrument),
                ..Default::default()
            },
        );
        document.submit(ProjectOperation::Text(patch))?;
        Ok(document.copy_library_instrument(target)?.xml().to_owned())
    }

    pub(crate) fn track_instrument_pending(&self, target: &str, cx: &App) -> bool {
        self.draft
            .as_ref()
            .and_then(|draft| draft.tracks.get(target))
            .is_some_and(|track| track.pending_except(None, cx))
    }

    pub fn pending(&self, cx: &App) -> bool {
        self.pending_except_track_body(None, cx)
    }

    /// Apply to Audio may settle its own Track body only. Check the same
    /// buffers as the normal project-wide Apply before allowing settlement.
    pub(crate) fn pending_except_track_body(&self, target: Option<&str>, cx: &App) -> bool {
        self.pending_except_body(target, None, cx)
    }

    pub(crate) fn pending_except_orchestra_body(&self, cx: &App) -> bool {
        self.pending_except_body(None, Some(InstrumentTab::Body), cx)
    }

    fn pending_except_body(
        &self,
        target: Option<&str>,
        except: Option<InstrumentTab>,
        cx: &App,
    ) -> bool {
        let Some(d) = &self.draft else { return false };
        d.title.read(cx).text() != d.base.edit.title.as_deref().unwrap()
            || d.score.read(cx).text() != d.base.edit.score_text.as_deref().unwrap()
            || d.code.pending(cx)
            || d.instrument_pending_except(except, cx)
            || d.tracks.iter().any(|(key, track)| {
                track.pending_except(
                    (target == Some(key.as_str())).then_some(InstrumentTab::Body),
                    cx,
                )
            })
    }

    /// Capture a destination decision without disabling the property inspector.
    /// The source continues to own local edits until the composer chooses Replace.
    pub(crate) fn draft_snapshot(&self, cx: &App) -> impl PartialEq + 'static + use<> {
        (self.revision, self.draft_values(cx))
    }

    pub(crate) fn begin_prompt(&mut self, cx: &mut Context<Self>) -> Option<EditSnapshot> {
        if self.prompt.is_some() {
            return None;
        }
        // The nonce also distinguishes prompts for different project entities.
        static NEXT_PROMPT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_PROMPT.fetch_add(1, Ordering::Relaxed);
        self.prompt = Some(id);
        self.prompt_epoch = Some(id);
        cx.notify();
        Some(EditSnapshot {
            id,
            revision: self.revision,
            values: self.draft_values(cx),
        })
    }

    pub(crate) fn finish_prompt(&mut self, snapshot: EditSnapshot, cx: &mut Context<Self>) -> bool {
        if self.prompt != Some(snapshot.id) {
            return false;
        }
        self.prompt = None;
        cx.notify();
        snapshot.revision == self.revision && snapshot.values == self.draft_values(cx)
    }

    pub(crate) fn selected_score(&self) -> Option<&str> {
        self.draft.as_ref()?.base.target.as_deref()
    }

    pub(crate) fn selected_phrase(&self) -> Option<(usize, &ScoreTarget)> {
        let id = self.selected_score()?;
        self.session
            .targets
            .iter()
            .enumerate()
            .find(|(_, target)| target.id == id)
    }

    fn focus_score(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && self.selected_score().is_some()
        {
            draft
                .score
                .update(cx, |editor, cx| editor.focus(window, cx));
            cx.notify();
        }
    }

    pub(crate) fn matches_target(&self, target: &Target) -> bool {
        match target {
            Target::Score(id) => self.selected_score() == Some(id.as_str()),
            Target::Object(key) => {
                self.inspected_object() == Some(key) && self.inspected_source_row().is_none()
            }
            Target::PatternSource(row, key) => {
                self.inspected_object() == Some(key)
                    && self.inspected_source_row() == Some(row.as_str())
            }
            Target::LiveCell(slot, id) => self.inspected_live_cell() == Some((slot, id.as_str())),
            Target::BinRoll(slot, id) => self.inspected_bin() == Some((slot, id.as_str())),
            Target::TrackClip(id) => {
                self.session.selected.is_empty() && self.selected_track_clip() == Some(id.as_str())
            }
            Target::Scores(ids) => ids.first().is_none_or(|id| {
                if id.starts_with("clip:") {
                    self.selected_track_clip() == Some(id.as_str())
                } else if id.starts_with("placement:") {
                    self.inspected_object()
                        .is_some_and(|key| key.to_opaque_id() == *id)
                } else {
                    self.selected_score() == Some(id.as_str())
                }
            }),
            Target::Instrument(id) => self.selected_instrument() == Some(id.as_str()),
        }
    }

    fn can_select(&self, target: &Target, cx: &App) -> bool {
        self.prompt.is_none()
            && !self.project_code_composing(cx)
            && self.draft.is_some()
            && match target {
                Target::LiveCell(slot, id) => self.inspect_live_cell(slot, id, None).is_some(),
                Target::BinRoll(slot, id) => self
                    .history()
                    .is_some_and(|h| h.document().clips_piano_roll(slot, id).is_ok()),
                Target::TrackClip(id) => self
                    .history()
                    .is_some_and(|h| h.document().audio_clip_path(id).is_some()),
                Target::Score(id) => self.session.targets.iter().any(|score| score.id == *id),
                Target::Object(key) => self
                    .history()
                    .is_some_and(|h| h.document().object_properties(&key.to_opaque_id()).is_ok()),
                Target::PatternSource(row, key) => self.history().is_some_and(|h| {
                    let doc = h.document();
                    let id = key.to_opaque_id();
                    doc.pattern_source_grid(row, &id).is_ok()
                        || doc.pattern_source_piano_roll(row, &id).is_ok()
                }),
                Target::Scores(ids) => {
                    let mut seen = std::collections::HashSet::new();
                    ids.iter()
                        .all(|id| seen.insert(id) && self.score_selection_target_exists(id))
                }
                Target::Instrument(id) => self
                    .instruments()
                    .iter()
                    .any(|instrument| instrument.id == *id),
            }
    }

    fn score_selection_target_exists(&self, id: &str) -> bool {
        self.history().is_some_and(|h| {
            if id.starts_with("clip:") {
                h.document().audio_clip_path(id).is_some()
            } else {
                h.document().score_selection_placement_key(id).is_some()
            }
        })
    }

    fn selection(&self, target: Target, cx: &App) -> Selection {
        Selection {
            target,
            origin: None,
            revision: self.revision,
            values: self.draft_values(cx),
        }
    }

    // An event can be delivered after another edit has changed the draft.
    // Recheck its authority before Workbench applies text or reveals a pane.
    pub(crate) fn selection_is_current(&self, selection: &Selection, cx: &App) -> bool {
        self.can_select(&selection.target, cx)
            && selection.revision == self.revision
            && selection.values == self.draft_values(cx)
    }

    // Changing the visible layers clears the inspection, but never consumes
    // a pending score text buffer. A prompt still owns its original scope.
    pub(crate) fn clear_for_navigation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.prompt.is_some() {
            return false;
        }
        if !self.score_selection().is_empty()
            || self.inspection.is_some()
            || self.track_clip.is_some()
        {
            self.accept_selection(&Target::Scores(Vec::new()), window, cx);
        }
        true
    }

    pub(crate) fn accept_selection(
        &mut self,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only Workbench may publish pending text. A direct or stale
        // selection must never drop buffers for the current target.
        if !self.can_select(target, cx) || (!self.matches_target(target) && self.pending(cx)) {
            return;
        }
        if let Target::TrackClip(id) = target {
            if self.matches_target(target) {
                return;
            }
            self.inspection = None;
            self.session.selected.clear();
            self.track_clip = Some(id.clone());
            self.revision += 1;
            cx.notify();
            return;
        }
        if !matches!(target, Target::Instrument(_) | Target::Scores(_)) {
            self.track_clip = None;
        }
        let embedded = match target {
            Target::PatternSource(row, key) => Some(self.inspect_source(key, row, None)),
            Target::BinRoll(slot, id) => Some(self.inspect_bin(slot, id)),
            Target::LiveCell(slot, id) => Some(self.inspect_live_cell(slot, id, None)),
            _ => None,
        };
        if let Some(next) = embedded {
            if self.matches_target(target) {
                return;
            }
            let Some(inspection) = next else { return };
            self.session.selected.clear();
            self.inspection = Some(inspection);
            self.revision += 1;
            cx.notify();
            return;
        }
        if let Target::Object(key) = target {
            // Revealing a covered editor for the same object preserves its
            // cached projection and selection. Commits refresh it separately.
            let id = key.to_opaque_id();
            let selected = if self.score_selection_target_exists(&id) {
                vec![id]
            } else {
                Vec::new()
            };
            if self.matches_target(target) && self.session.selected == selected {
                return;
            }
            self.inspection = self.inspect(key, None);
            self.session.selected = selected;
            self.revision += 1;
            cx.notify();
            return;
        }
        if let Target::Scores(ids) = target {
            // A marquee and Shift-click leave keyboard focus on the score.
            // Clearing selection alone must never replace an unsaved buffer.
            let switch = !self.matches_target(target);
            self.track_clip = ids.first().filter(|id| id.starts_with("clip:")).cloned();
            if ids.first().is_none_or(|id| !id.starts_with("placement:")) {
                self.inspection = None;
            }
            self.session.selected.clone_from(ids);
            if switch {
                self.restore_score_selection(None, window, cx);
            } else {
                self.revision += 1;
                cx.notify();
            }
            return;
        }
        if matches!(target, Target::Score(_)) {
            self.inspection = None;
        }
        if !self.matches_target(target) {
            self.build_draft(Some(target), None, false, window, cx);
        }
        if let Target::Instrument(id) = target
            && self.selected_instrument() == Some(id.as_str())
            && let Some(key) = self
                .history()
                .and_then(|history| history.document().assignment_key(id))
            && self
                .midi_routing
                .focus(crate::engine::input::routing::FocusedTarget::Orchestra(key))
        {
            cx.notify();
        }
        if let Target::Score(id) = target {
            self.session.selected = vec![id.clone()];
            self.focus_score(window, cx);
        } else if let Some(editor) = self.instrument_editor(self.instrument_tab()) {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    pub(crate) fn request_switch(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.can_select(&target, cx) {
            cx.emit(Selection {
                origin: Some(window.window_handle()),
                ..self.selection(target, cx)
            });
        }
    }

    pub(super) fn restore_edited_selection(
        &mut self,
        previous_editor: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A single clip added or restored by history reveals its editor.
        // Selection from the canvas keeps keyboard focus on the canvas.
        if let [target] = self.session.selected.as_slice()
            && target.starts_with("clip:")
        {
            let target = Target::TrackClip(target.clone());
            self.session.selected.clear();
            self.reset_draft(window, cx);
            cx.emit(self.selection(target, cx));
        } else {
            self.restore_score_selection(previous_editor, window, cx);
        }
    }

    pub(super) fn restore_score_selection(
        &mut self,
        previous_editor: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A Track clip can lead a mixed selection. Rebinding its inspector
        // must not replace the remaining targets with a single-clip click.
        self.track_clip = self
            .session
            .selected
            .first()
            .filter(|id| id.starts_with("clip:"))
            .cloned();
        if self.track_clip.is_some() {
            self.inspection = None;
            self.reset_draft(window, cx);
            return;
        }
        // Non-text placements have their own inspector and no GenericScore
        // buffer. Always rebase the text draft before publishing a selection.
        if let Some(target) = self
            .session
            .selected
            .first()
            .filter(|id| id.starts_with("placement:"))
        {
            let key = self
                .history()
                .and_then(|h| h.document().score_selection_placement_key(target));
            self.reset_draft(window, cx);
            self.inspection = key.as_ref().and_then(|key| self.inspect(key, None));
            if self.session.selected.len() == 1
                && let Some(key) = key
                && self.inspection.is_some()
            {
                cx.emit(self.selection(Target::Object(key), cx));
            }
            cx.notify();
            return;
        }
        let primary = self
            .session
            .selected
            .first()
            .cloned()
            .or(previous_editor)
            .map(Target::Score);
        self.build_draft(primary.as_ref(), None, false, window, cx);
        cx.notify();
    }

    pub(super) fn reconcile_structure(
        &mut self,
        change: &StructureChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match change {
            StructureChange::Added { target } if target.starts_with("placement:") => {
                self.reset_draft(window, cx);
                if let Some(key) = self
                    .history()
                    .and_then(|h| h.document().structure_placement_key(target))
                {
                    let object = Target::Object(key);
                    cx.emit(self.selection(object, cx));
                }
            }
            StructureChange::Added { target } => {
                let target = Target::Score(target.clone());
                self.build_draft(Some(&target), None, false, window, cx);
                cx.emit(self.selection(target, cx));
            }
            StructureChange::Removed { .. }
            | StructureChange::GroupAdded { .. }
            | StructureChange::GroupMoved { .. }
            | StructureChange::GroupRenamed { .. }
            | StructureChange::GroupRemoved { .. }
            | StructureChange::LayerAdded { .. }
            | StructureChange::LayerMoved { .. }
            | StructureChange::LayersRemoved
            | StructureChange::LayersRestored
            | StructureChange::LayerRemoved { .. } => {
                // Removing a parent also detaches all selected descendants.
                let primary = self.session.selected.first().cloned();
                let mut selected = std::mem::take(&mut self.session.selected);
                selected.retain(|id| self.score_selection_target_exists(id));
                self.session.selected = selected;
                if primary.as_ref() != self.session.selected.first()
                    && !self.session.selected.is_empty()
                {
                    self.restore_score_selection(None, window, cx);
                    return;
                }
                let lost_score = self.session.selected.is_empty()
                    && self.track_clip.is_none()
                    && self.inspection.is_none()
                    && self.selected_score().is_some_and(|id| {
                        primary.as_deref().is_none_or(|first| first == id)
                            && !self.score_selection_target_exists(id)
                    });
                self.reset_draft(window, cx);
                if lost_score && let Some(selected) = self.selected_score() {
                    self.session.selected = vec![selected.to_owned()];
                }
            }
        }
    }

    // Programmatic buffer replacements can bypass InputEvent::Change.
    fn draft_values(&self, cx: &App) -> Option<Values> {
        let draft = self.draft.as_ref()?;
        Some(Values {
            title: draft.title.read(cx).text().clone(),
            score: draft.score.read(cx).text().clone(),
            code: draft.code.values(cx),
            instrument: InstrumentTab::EDITABLE.map(|tab| {
                draft
                    .instrument_editor(tab)
                    .map(|editor| editor.read(cx).text().clone())
            }),
            tracks: draft
                .tracks
                .iter()
                .map(|(target, track)| {
                    let texts = track
                        .editors
                        .iter()
                        .map(|editor| editor.as_ref().map(|e| e.read(cx).text().clone()))
                        .collect();
                    (target.clone(), texts)
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{InstrumentTab, ProjectEditor, Target};
    use gpui_kit::{self as gpui, AppContext, EmptyView, TestAppContext, component::Root};
    use std::path::PathBuf;

    #[gpui::test]
    fn selecting_another_score_preserves_the_title_editor(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut project = None;
        let (_, view) = cx.add_window_view(|window, cx| {
            let editor = cx.new(|cx| {
                let mut editor = ProjectEditor::open(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../rust/fixtures/targets.blue"),
                    true,
                );
                editor.reset_draft(window, cx);
                editor
            });
            project = Some(editor.clone());
            Root::new(cx.new(|_| EmptyView), window, cx)
        });
        let project = project.unwrap();
        view.update(|window, cx| {
            let draft = project.read(cx).draft.as_ref().unwrap();
            let title = draft.title.clone();
            let old_score = draft.score.clone();
            let body = draft.body.clone().unwrap();
            title.update(cx, |title, cx| {
                title.focus(window, cx);
                title.set_selected_range(1..4, cx);
            });

            let target = project.read(cx).session.targets[1].id.clone();
            project.update(cx, |project, cx| {
                let selection = project.selection(Target::Score(target.clone()), cx);
                assert!(project.selection_is_current(&selection, cx));
                project.accept_selection(&selection.target, window, cx);
                assert!(!project.selection_is_current(&selection, cx));
            });

            let project = project.read(cx);
            let draft = project.draft.as_ref().unwrap();
            assert_eq!(project.selected_score(), Some(target.as_str()));
            assert_ne!(draft.score, old_score);
            assert_eq!(draft.title, title);
            assert_eq!(draft.body.as_ref(), Some(&body));
            assert_eq!(title.read(cx).selections(), vec![(1..4, false)]);
            assert!(!project.pending(cx));
        });
    }

    #[gpui::test]
    fn a_hidden_instrument_buffer_invalidates_a_pending_selection(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut project = None;
        let (_, view) = cx.add_window_view(|window, cx| {
            let editor = cx.new(|cx| {
                let mut editor = ProjectEditor::open(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../rust/fixtures/targets.blue"),
                    true,
                );
                editor.reset_draft(window, cx);
                editor
            });
            project = Some(editor.clone());
            Root::new(cx.new(|_| EmptyView), window, cx)
        });
        view.update(|window, cx| {
            project.unwrap().update(cx, |project, cx| {
                let comments = project
                    .instrument_editor(InstrumentTab::Comments)
                    .unwrap()
                    .clone();
                let target = project.session.targets[1].id.clone();
                let selection = project.selection(Target::Score(target), cx);
                let snapshot = project.begin_prompt(cx).unwrap();
                assert_eq!(project.instrument_tab(), InstrumentTab::Body);

                comments.update(cx, |editor, cx| {
                    editor.set_value("Hidden\n\ttext", window, cx)
                });
                assert!(project.pending(cx));
                assert!(!project.finish_prompt(snapshot, cx));
                assert!(!project.selection_is_current(&selection, cx));
                assert!(!project.history().unwrap().dirty());

                project.set_instrument_tab(InstrumentTab::Comments, window, cx);
                assert_eq!(
                    project.instrument_editor(InstrumentTab::Comments),
                    Some(&comments)
                );
                assert_eq!(comments.read(cx).text(), "Hidden\n\ttext");
                assert!(project.instrument_editor(InstrumentTab::Udo).is_none());
            });
        });
    }

    #[gpui::test]
    fn a_reply_for_a_replaced_editor_cannot_clear_the_current_prompt(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let previous = cx.new(|_| ProjectEditor::untitled());
            let current = cx.new(|_| ProjectEditor::untitled());
            let previous_reply =
                previous.update(cx, |project, cx| project.begin_prompt(cx).unwrap());
            current.update(cx, |project, cx| {
                let current_reply = project.begin_prompt(cx).unwrap();
                assert!(!project.finish_prompt(previous_reply, cx));
                assert!(project.begin_prompt(cx).is_none());
                assert!(project.finish_prompt(current_reply, cx));
                assert!(project.begin_prompt(cx).is_some());
            });
        });
    }
}
