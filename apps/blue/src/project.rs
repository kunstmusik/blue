mod draft;
mod file;
mod history_reset;
mod inspection;
pub(crate) use inspection::{
    MachineBinding, PatternBinding, PianoRollBinding, PianoRollChange, PolyBinding, RollOwner,
    SoundObjectBinding,
};
mod media;
pub(crate) use media::WaveformPreview;
#[cfg(test)]
mod keeps_playing_tests;
pub(crate) mod package_verification;
mod playback;
mod session;
pub(crate) use playback::{
    PlaybackCompletion, PlaybackScope, PlaybackSnapshot, SharedScore, meter_layout,
    metering_requested,
};
pub(crate) use session::{
    ClojureLibraryGrant, Grant, ProjectSession, SourceDirectory, compile_diagnostic,
};
mod unavailable;

use crate::history::ProjectHistory;
use blue_data::project::{
    ArrangementActionKind, ArrangementEdit, ArrangementPatch, ChangeKind, InstrumentTarget,
    MarkerState, PianoNoteClipboard, ProjectOperation, ScoreTarget, ScriptKind, Transport,
};
use draft::{Draft, InstrumentTabs};
pub(crate) use draft::{InstrumentTab, Selection, Target, TextChanged};
use gpui_kit::*;
use session::{Edit, Publication, Save};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub enum Command<'a> {
    Apply,
    /// An idle typing group must never open a modal or replace the input.
    SettleText,
    ApplyTrack(&'a str),
    Operation(Box<ProjectOperation>, &'static str),
    Undo,
    Redo,
    Save,
    SaveAs(&'a Path),
    Discard,
    Tool(Box<blue_host::mcp::edit::Applied>),
}

impl From<ProjectOperation> for Command<'_> {
    fn from(edit: ProjectOperation) -> Self {
        let label = match &edit {
            ProjectOperation::Transport(p) if p.range.end < 0. => "Set render start",
            ProjectOperation::Transport(_) => "Set render range",
            ProjectOperation::ScoreTiming(p) => p.edit.label(),
            ProjectOperation::Clips(p) => p.op.label(),
            ProjectOperation::AudioClip(p) => p.op.label(),
            ProjectOperation::AudioRepair(_) => "Relink Missing Audio",
            ProjectOperation::ClipsPlacement(p) if p.request.clip_id.is_some() => {
                "Place Clip in Score"
            }
            ProjectOperation::ClipsPlacement(_) => "Place Scene in Score",
            ProjectOperation::Text(_) => "Edit project",
            ProjectOperation::BlueLive(patch) => patch.edit.label(),
            ProjectOperation::ScratchPad(_) => "Edit Scratch Pad",
            ProjectOperation::MidiInput(_) => "Edit MIDI Input",
            ProjectOperation::ProjectProperties(_) => "Edit Project Properties",
            ProjectOperation::ProjectCode(p) => p.field.label(),
            ProjectOperation::Arrangement(p) => p.op.label(),
            ProjectOperation::Marker(p) => p.op.label(),
            ProjectOperation::ProjectOpcode(p) => p.label(),
            ProjectOperation::ProjectOpcodeDefinition(p) => p.label(),
            ProjectOperation::Automation(p) => p.op.label(),
            ProjectOperation::Mixer(p) => p.op.label(),
            ProjectOperation::Layer(p) => p.op.label(),
            ProjectOperation::Placement(p) => p.op.label(),
            ProjectOperation::AutomationRange(p) => p.transform.label(),
            ProjectOperation::ObjectProperties(p) => p.op.label(),
            ProjectOperation::PatternGrid(p) => p.op.label(),
            ProjectOperation::PatternSourceGrid(p) => p.op.label(),
            ProjectOperation::PianoRoll(p) => p.op.label(),
            ProjectOperation::PatternSourcePianoRoll(p) => p.op.label(),
            ProjectOperation::ClipsPianoRoll(p) => p.op.label(),
            ProjectOperation::BlueLivePatternGrid(p) => p.op.label(),
            ProjectOperation::BlueLivePianoRoll(p) => p.op.label(),
            ProjectOperation::SoundObject(p) => p.op.label(),
            ProjectOperation::NoteProcessors(p) => p.op.label(),
            ProjectOperation::Structure(p) => p.op.label(),
            ProjectOperation::Freeze(p) => p.label(),
            ProjectOperation::ObjectiveDurations(_) => "Set Subjective Time to Objective Time",
            ProjectOperation::Selection(p) => p.op.label(),
        };
        Self::Operation(Box::new(edit), label)
    }
}

/// Changes the buffer entities or their selection, not the text inside an editor.
pub(crate) struct DraftReplaced;
impl EventEmitter<DraftReplaced> for ProjectEditor {}

/// A builder was just created or converted through a committed operation.
pub(crate) struct BuilderAuthored(pub String);
impl EventEmitter<BuilderAuthored> for ProjectEditor {}

pub(crate) struct ScoreChanged {
    pub(crate) added_clip: Option<String>,
}
impl EventEmitter<ScoreChanged> for ProjectEditor {}

pub(crate) struct AutomationCatalogChanged;
impl EventEmitter<AutomationCatalogChanged> for ProjectEditor {}

/// Insert transfers belong to one open project. A successful copy replaces
/// the previous payload even when the two entries have different kinds.
pub(crate) enum MixerClipboard {
    Effect(blue_data::project::EffectTransfer),
    Send(blue_data::project::SendTransfer),
}

pub struct ProjectEditor {
    session: ProjectSession,
    pub(crate) recovery: crate::recovery::Recovery,
    pub(crate) midi_routing: crate::engine::input::routing::Routing,
    /// Edit Mode of the builders this session made for Tracks, which outlives
    /// their editor windows. The key names one instrument of one Track.
    pub(crate) track_builder_modes: std::collections::HashMap<(String, u64), bool>,
    media: media::MediaLayout,
    clipboard: Option<blue_data::project::ScoreClipboard>,
    mixer_clipboard: Option<MixerClipboard>,
    piano_note_clipboard: Option<PianoNoteClipboard>,
    inspection: Option<inspection::Inspection>,
    track_clip: Option<String>,
    pub(crate) draft: Option<Box<Draft>>,
    instrument_tabs: InstrumentTabs,
    /// Tracks whose instrument editor is open, each with its own page.
    open_tracks: BTreeSet<String>,
    track_tabs: BTreeMap<String, InstrumentTabs>,
    pub(crate) message: String,
    /// A message for the output, taken by the window that shows it.
    pub(crate) script_notice: Option<String>,
    pub(crate) script_prompt: Option<crate::script_permission::Pending>,
    prompt: Option<u64>,
    reset_permission: Option<history_reset::Permission>,
    // A closed prompt still invalidates requests captured before it opened.
    prompt_epoch: Option<u64>,
    revision: u64,
    // Last document revision that changed the project UDO list, including replay.
    pub(crate) opcode_revision: u32,
    /// The last command repaired media in place.
    media_repaired: bool,
    /// How often the user has taken each script permission back
    /// (JavaScript, Java, External, Clojure libraries).
    revocations: [u32; 4],
}

impl ProjectEditor {
    pub(crate) fn new(session: ProjectSession) -> Self {
        Self {
            session,
            recovery: Default::default(),
            midi_routing: Default::default(),
            track_builder_modes: Default::default(),
            media: Default::default(),
            draft: None,
            instrument_tabs: InstrumentTabs::default(),
            open_tracks: Default::default(),
            track_tabs: Default::default(),
            clipboard: None,
            mixer_clipboard: None,
            piano_note_clipboard: None,
            inspection: None,
            track_clip: None,
            message: String::new(),
            script_notice: None,
            script_prompt: None,
            prompt: None,
            reset_permission: None,
            prompt_epoch: None,
            revision: 0,
            opcode_revision: 0,
            media_repaired: false,
            revocations: [0; 4],
        }
    }

    pub fn load(path: PathBuf) -> Self {
        Self::open(path, false)
    }

    pub fn open(path: PathBuf, edit: bool) -> Self {
        Self::with_runtime(path, edit, None, None)
    }

    pub fn with_runtime(
        path: PathBuf,
        edit: bool,
        jar: Option<PathBuf>,
        audio_root: Option<PathBuf>,
    ) -> Self {
        Self::new(ProjectSession::open(path, edit, jar, audio_root))
    }

    pub(crate) fn reload_from_disk(&self) -> Result<Self, String> {
        let path = self
            .path()
            .filter(|_| self.history().is_some())
            .ok_or("Revert requires a saved, editable project.")?;
        if path.is_symlink() {
            return Err(format!(
                "Could not revert {}. The project was replaced by a symbolic link.",
                path.display()
            ));
        }
        let jar = self.session.launch_jar().map(Path::to_path_buf);
        // A withdrawn launch permission does not come back with Revert.
        let granted = self.session.grant(ScriptKind::Java) == Some(Grant::Launch);
        let mut editor = Self::with_runtime(
            path.to_owned(),
            true,
            jar.clone().filter(|_| granted),
            self.session.launch_audio_root(),
        );
        editor.session.set_launch_jar(jar);
        if editor.history().is_none() {
            return Err(format!(
                "Could not revert {}.\n\n{}",
                path.display(),
                editor.diagnostics().join("\n")
            ));
        }
        Ok(editor)
    }

    pub fn new_project(cx: &App) -> Self {
        let xml = crate::settings::current(cx)
            .project_xml()
            .unwrap_or_else(|message| {
                eprintln!("Cannot apply project defaults: {message}");
                include_str!("../samples/NewProject.blue").into()
            });
        Self::new(ProjectSession::untitled(&xml))
    }

    /// The playable seed used by development launch and editor tests.
    pub fn untitled() -> Self {
        Self::new(ProjectSession::untitled(include_str!(
            "../samples/Untitled.blue"
        )))
    }

    /// What names the project across an MCP server run.
    pub(crate) fn control_keys(&self) -> Vec<String> {
        let document = self
            .history()
            .map(|history| history.document().document_id().to_owned());
        let path = self.path().map(|path| path.display().to_string());
        document.into_iter().chain(path).collect()
    }

    pub(crate) fn recovery_base(&self) -> Option<std::sync::Arc<str>> {
        self.session.recovery_base()
    }

    pub fn path(&self) -> Option<&Path> {
        self.session.path()
    }

    pub fn directory(&self) -> Option<&Path> {
        self.session.directory()
    }

    pub(crate) fn save_directory(&self) -> Option<&Path> {
        self.session
            .save_directory()
            .or_else(|| self.recovery.save_hint.as_deref()?.parent())
    }

    pub(crate) fn save_name(&self) -> &str {
        self.recovery
            .save_hint
            .as_deref()
            .filter(|_| self.path().is_none())
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled.blue")
    }

    pub(crate) fn source_directory(&self) -> Option<SourceDirectory> {
        self.session.source_directory()
    }

    pub(crate) fn editor_revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn protect_invalid_xml(&mut self) {
        self.session.protect_invalid_xml();
    }

    pub fn history(&self) -> Option<&ProjectHistory> {
        self.session.history()
    }

    pub(crate) fn transport(&self) -> Option<&Transport> {
        self.session.transport.as_ref()
    }

    pub(crate) fn marker_state(&self) -> Option<&MarkerState> {
        self.session.markers.as_ref()
    }

    pub(crate) fn project_properties(&self) -> Option<blue_data::project::ProjectProperties> {
        self.session.document()?.project_properties().ok()
    }

    pub(crate) fn instruments(&self) -> &[InstrumentTarget] {
        &self.session.instruments
    }

    pub fn diagnostics(&self) -> &[String] {
        &self.session.diagnostics
    }

    /// Only a successful load establishes this immutable prefix. Failed
    /// loads and subsequent generation errors stay on the diagnostic path.
    pub(crate) fn load_warnings(&self) -> &[String] {
        &self.session.diagnostics[..self.session.warnings]
    }

    pub(crate) fn generation_revision(&self) -> u64 {
        self.session.generation_revision
    }

    #[cfg(test)]
    pub fn csd(&self) -> Option<SharedString> {
        self.session.csd.clone().map(SharedString::from)
    }

    pub fn identify(&self, window: &mut Window, cx: &mut App) {
        let edited = self.history().is_some_and(|h| h.dirty());
        crate::window_frame::set_title(window, cx, &self.window_title(edited));
        window.set_document_path(self.path());
        window.set_window_edited(edited);
    }

    pub(crate) fn window_title(&self, edited: bool) -> String {
        let Some(name) = self.path().and_then(Path::file_name) else {
            return "Blue - New Project - [UNSAVED PROJECT]".into();
        };
        let suffix = if self.history().is_none() {
            "  ·  Read only"
        } else if edited {
            " - [modified]"
        } else {
            ""
        };
        format!("Blue - {}{suffix}", name.to_string_lossy())
    }

    pub(crate) fn with_javascript(mut self) -> Self {
        self.session.authorize_javascript();
        self
    }

    pub(crate) fn script_prompt_open(&self) -> bool {
        self.script_prompt
            .as_ref()
            .is_some_and(crate::script_permission::Pending::is_open)
    }

    pub(crate) fn document(&self) -> Option<&blue_data::project::ProjectDocument> {
        self.session.document()
    }

    pub(crate) fn grant(&self, kind: ScriptKind) -> Option<Grant> {
        self.session.grant(kind)
    }

    pub(crate) fn clojure_libraries_grant(&self) -> Option<Grant> {
        self.session.clojure_libraries_grant()
    }

    pub(crate) fn clojure_libraries_grant_entry(&self) -> Option<&ClojureLibraryGrant> {
        self.session.clojure_libraries_grant_entry()
    }

    pub(crate) fn can_run_clojure_libraries(&self) -> bool {
        self.session.can_run_clojure_libraries()
    }

    pub(crate) fn allow_clojure_libraries(
        &mut self,
        grant: Grant,
        fingerprint: String,
        dependencies: Vec<blue_data::project::ClojureDependency>,
    ) {
        self.session
            .allow_clojure_libraries(grant, fingerprint, dependencies);
    }

    pub(crate) fn withdraw_clojure_libraries(&mut self) {
        self.session.withdraw_clojure_libraries();
    }

    pub(crate) fn revoke_clojure_libraries(&mut self) {
        self.withdraw_clojure_libraries();
        self.revocations[crate::script_permission::CLOJURE_LIBRARIES_REVOCATION] += 1;
    }

    pub(crate) fn can_run(&self, kind: ScriptKind) -> bool {
        self.session.can_run(kind)
    }

    /// The caller takes this from the user.
    pub(crate) fn allow(&mut self, kind: ScriptKind, grant: Grant) {
        self.session.allow(kind, grant);
    }

    pub(crate) fn set_user_python_lib(&mut self, folder: Option<PathBuf>) {
        self.session.set_user_python_lib(folder);
    }

    pub(crate) fn use_helper(&mut self, jar: &Path) {
        self.session.use_helper(jar);
    }

    pub(crate) fn withdraw(&mut self, kind: ScriptKind) {
        self.session.withdraw(kind);
    }

    /// The user takes a permission back. Unlike a changed script, which only
    /// ends the grant, this also ends what is being prepared with it.
    pub(crate) fn revoke(&mut self, kind: ScriptKind) {
        self.withdraw(kind);
        self.revocations[kind as usize] += 1;
    }

    /// Whether the last command repaired media under an unchanged revision.
    pub(crate) fn take_media_repaired(&mut self) -> bool {
        std::mem::take(&mut self.media_repaired)
    }

    pub(crate) fn revocations(&self) -> [u32; 4] {
        self.revocations
    }

    pub(crate) fn launch_jar(&self) -> Option<&Path> {
        self.session.launch_jar()
    }

    pub(crate) fn canonical_path(&self) -> Option<&Path> {
        self.session.canonical_path()
    }

    pub(crate) fn on_disk(&self, kind: ScriptKind) -> Option<&str> {
        let on_disk = self.session.on_disk.as_ref()?;
        Some(&on_disk[kind as usize])
    }

    pub(crate) fn set_on_disk(&mut self, fingerprints: [String; 3]) {
        self.session.on_disk = Some(fingerprints);
        self.session.changed = [false; 3];
    }

    pub(crate) fn external_grant_fingerprint(&self) -> Option<&str> {
        self.session.external_grant_fingerprint()
    }

    pub(crate) fn clojure_libraries_on_disk(&self) -> Option<&str> {
        self.session.clojure_libraries_on_disk.as_deref()
    }

    pub(crate) fn set_clojure_libraries_on_disk(&mut self, fingerprint: String) {
        self.session.clojure_libraries_on_disk = Some(fingerprint);
        self.session.clojure_libraries_changed = false;
    }

    pub(crate) fn scripts_changed(&self, kind: ScriptKind) -> bool {
        self.session.changed[kind as usize]
    }

    pub(crate) fn set_scripts_changed(&mut self, kind: ScriptKind) {
        self.session.changed[kind as usize] = true;
    }

    pub(crate) fn clojure_libraries_changed(&self) -> bool {
        self.session.clojure_libraries_changed
    }

    pub(crate) fn set_clojure_libraries_changed(&mut self) {
        self.session.clojure_libraries_changed = true;
    }

    pub(crate) fn javascript_enabled(&self) -> bool {
        self.session.javascript_enabled()
    }

    pub fn java_enabled(&self) -> bool {
        self.session.java_enabled()
    }

    pub(crate) fn java_config(&self) -> Option<&blue_host::JavaConfig> {
        self.session.java_config()
    }

    pub(crate) fn java_config_for(&self, clojure: bool) -> Option<blue_host::JavaConfig> {
        self.session.java_config_for(clojure)
    }

    /// The runtimes and files granted at launch, for one host request.
    pub(crate) fn host_options(&self) -> Option<blue_host::Options> {
        self.session.host_options()
    }

    pub fn host_enabled(&self) -> bool {
        self.session.host_enabled()
    }

    #[cfg(test)]
    pub fn host_snapshot(
        &self,
    ) -> Option<(blue_host::Options, blue_data::project::ProjectDocument)> {
        self.session.host_snapshot()
    }

    pub(crate) fn disk_snapshot(
        &self,
    ) -> Option<(blue_host::Options, blue_data::project::ProjectDocument)> {
        Some((
            self.session.host_options().unwrap_or_default(),
            self.session.document()?.clone(),
        ))
    }

    pub(crate) fn playback_snapshot(&self) -> Option<PlaybackSnapshot> {
        self.session.playback_snapshot()
    }

    pub(crate) fn playback_scope(&self) -> Option<PlaybackScope> {
        self.session.playback_scope()
    }

    pub(crate) fn generated(&mut self, result: Option<Result<&str, &str>>) {
        self.session.generated(result);
    }

    pub(crate) fn inspected_placement(&self) -> Option<blue_data::project::PlacementKey> {
        if self.inspected_source_row().is_some()
            || self.inspected_bin().is_some()
            || self.inspected_live_cell().is_some()
        {
            return None;
        }
        if let Some(key) = self.inspected_object() {
            return Some(key.clone());
        }
        let [id] = self.score_selection() else {
            return None;
        };
        self.history()?.document().score_placement_key(id)
    }

    pub(crate) fn selected_track_clip(&self) -> Option<&str> {
        self.track_clip.as_deref()
    }

    pub(crate) fn score_selection(&self) -> &[String] {
        &self.session.selected
    }

    pub(crate) fn multi_selection_with_clips(&self) -> bool {
        self.score_selection().len() > 1
            && self
                .score_selection()
                .iter()
                .any(|id| id.starts_with("clip:"))
    }

    pub(crate) fn mixer_clipboard(&self) -> Option<&MixerClipboard> {
        self.mixer_clipboard.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn effect_clipboard(&self) -> Option<&blue_data::project::EffectTransfer> {
        match self.mixer_clipboard()? {
            MixerClipboard::Effect(effect) => Some(effect),
            MixerClipboard::Send(_) => None,
        }
    }

    pub(crate) fn set_mixer_clipboard(&mut self, transfer: MixerClipboard) {
        // Menus read the buffer when opened. Copy has no project observers.
        self.mixer_clipboard = Some(transfer);
    }

    pub(crate) fn score_clipboard(&self) -> Option<&blue_data::project::ScoreClipboard> {
        self.clipboard.as_ref()
    }

    pub(crate) fn has_score_clipboard(&self) -> bool {
        self.clipboard.is_some()
    }

    pub(crate) fn set_score_clipboard(
        &mut self,
        value: blue_data::project::ScoreClipboard,
        cx: &mut Context<Self>,
    ) {
        self.clipboard = Some(value);
        cx.notify();
    }

    pub(crate) fn prompt_active(&self) -> bool {
        self.prompt.is_some()
    }

    pub(crate) fn prompt_epoch(&self) -> Option<u64> {
        self.prompt_epoch
    }

    pub(crate) fn can_read_piano_notes(&self) -> bool {
        self.history().is_some() && self.prompt.is_none()
    }

    pub(crate) fn piano_note_clipboard(&self) -> Option<&PianoNoteClipboard> {
        self.piano_note_clipboard.as_ref()
    }

    pub(crate) fn set_piano_note_clipboard(
        &mut self,
        clipboard: PianoNoteClipboard,
        cx: &mut Context<Self>,
    ) {
        self.piano_note_clipboard = Some(clipboard);
        cx.notify();
    }

    pub(crate) fn can_set_range(&self, cx: &App) -> bool {
        self.can_prepare_edit() && !self.pending(cx)
    }

    /// A fresh interaction can settle shared text before building its patch.
    /// Already prepared operations still require can_set_range.
    pub(crate) fn can_prepare_edit(&self) -> bool {
        self.history().is_some() && self.draft.is_some() && self.prompt.is_none()
    }

    #[cfg(test)]
    pub fn command(
        &mut self,
        cmd: Command<'_>,
        mut stop: impl FnMut(&mut App),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.command_with_playback(cmd, false, |cx, _| stop(cx), window, cx)
    }

    pub fn command_with_playback(
        &mut self,
        cmd: Command<'_>,
        preserve_history: bool,
        mut reconcile: impl FnMut(
            &mut App,
            Option<(
                &blue_data::project::ProjectDocument,
                blue_data::project::LiveEdit,
            )>,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if matches!(cmd, Command::Operation(..) | Command::Tool(_)) && !self.can_set_range(cx) {
            return false;
        }
        // A background edit must never consume a one-shot confirmation
        // or ask to erase undo history. Only a repeated user action may.
        let idle = matches!(cmd, Command::SettleText);
        let preserve_history = preserve_history || idle;
        let request = if preserve_history {
            None
        } else {
            history_reset::Request::for_command(&cmd)
        };
        let permission = if preserve_history {
            None
        } else {
            self.take_reset(&request, window, cx)
        };
        let Some(draft) = &self.draft else {
            return false;
        };
        cx.notify();
        self.message.clear();
        let closing_track = matches!(cmd, Command::ApplyTrack(_));
        if !closing_track && self.project_code_composing(cx) {
            self.message = "Finish composing text in the project code editor first.".into();
            return false;
        }
        // A failed automatic retry leaves both the editor version and
        // any explicit, revision-bound permission unchanged.
        if !preserve_history {
            self.revision += 1;
        }
        self.media_repaired = false;
        if matches!(cmd, Command::Discard) {
            self.reset_draft(window, cx);
            return false;
        }
        if matches!(cmd, Command::Undo | Command::Redo) && self.pending(cx) {
            self.message = "Finish editing the project text before moving through history.".into();
            return false;
        }
        let save = match cmd {
            Command::Save => Some(Save::Existing),
            Command::SaveAs(path) => Some(Save::New(path)),
            _ => None,
        };
        let saving_existing = matches!(save, Some(Save::Existing));
        let author_builder = matches!(
            &cmd,
            Command::Operation(operation, _) if matches!(
                operation.as_ref(),
                ProjectOperation::Arrangement(ArrangementPatch {
                    op: ArrangementEdit::AddBsb {} | ArrangementEdit::ConvertGenericToBsb { .. },
                    ..
                })
            )
        );
        let authored_track = match &cmd {
            Command::Operation(operation, _) => match operation.as_ref() {
                ProjectOperation::Layer(patch) => matches!(
                    patch.op,
                    blue_data::project::LayerEdit::NewInstrument {
                        instrument: blue_data::project::TrackInstrumentKind::BlueSynthBuilder,
                    }
                )
                .then(|| patch.target.clone()),
                _ => None,
            },
            _ => None,
        };
        let relink_path = match &cmd {
            Command::Operation(operation, _) => match operation.as_ref() {
                ProjectOperation::AudioClip(patch) => patch.op.relink_path().map(str::to_owned),
                ProjectOperation::SoundObject(patch) => match &patch.op {
                    blue_data::project::SoundObjectEdit::ReplaceAudioFileSource {
                        file_path,
                        ..
                    } => Some(file_path.clone()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let edit = match cmd {
            Command::Operation(operation, label) => {
                // A single inspected waveform has no canvas highlight. Keep
                // its key across transforms and replacement, including undo.
                let previous = if self.session.selected.is_empty()
                    && let Some(clip) = &self.track_clip
                    && let ProjectOperation::Selection(patch) = operation.as_ref()
                    && matches!(
                        &patch.op,
                        blue_data::project::SelectionEdit::Transform { .. }
                            | blue_data::project::SelectionEdit::ReplaceTrackAudio { .. }
                    ) {
                    Some(session::PreviousEditor::Clip(clip))
                } else {
                    draft
                        .base
                        .target
                        .as_deref()
                        .map(session::PreviousEditor::Score)
                };
                Edit::Operation(*operation, label, previous)
            }
            Command::ApplyTrack(target) => match draft.closing_track(target, cx) {
                Ok(edit) => edit,
                Err(message) => {
                    self.message = message.into();
                    return false;
                }
            },
            Command::Undo => Edit::Undo,
            Command::Redo => Edit::Redo,
            Command::Tool(edit) => Edit::Tool(edit),
            _ => Edit::Text {
                base: &draft.base,
                title: draft.title.read(cx).value().to_string(),
                score: draft.score.read(cx).value().to_string(),
                instrument: draft.instrument_edit(cx),
                code: draft.code_changes(cx),
                tracks: draft.track_changes(cx),
            },
        };
        let old_sample_rate = self.transport().map(Transport::score_sample_rate);
        let previous_clock = self.transport().and_then(Transport::track_audio_clock);
        let keys = save.is_some().then(|| self.control_keys());
        if let Some(permission) = permission {
            self.session.allow_reset(permission);
        }
        let outcome = match self
            .session
            .execute_with_playback(edit, save, |edit| reconcile(cx, edit))
        {
            Ok(outcome) => outcome,
            Err(error) => {
                self.message = error.to_string();
                if let (Some(request), crate::history::CommandError::Oversized(reset)) =
                    (request, error)
                {
                    self.request_reset(request, reset, window, cx);
                }
                return false;
            }
        };
        if preserve_history {
            self.revision += 1;
        }
        if outcome.change.is_some()
            || matches!(
                outcome.publication,
                Ok(Publication::Saved | Publication::Retargeted)
            )
        {
            self.update_recovery(cx);
        }
        let retargeted = matches!(outcome.publication, Ok(Publication::Retargeted));
        if (retargeted || outcome.change.is_some())
            && let Some(document) = self.session.document()
        {
            self.midi_routing.reconcile(document);
        }
        match outcome.publication {
            Ok(Publication::Saved | Publication::Retargeted) => {
                if let Some(path) = self.path() {
                    crate::recents::record(path, cx);
                }
                crate::script_permission::saved(self, cx);
                if let Some(keys) = keys {
                    crate::controls::permission::saved(&keys, self.control_keys(), cx);
                }
            }
            Ok(Publication::Skipped) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.message = "File already exists. Choose an unused name with Save As.".into();
            }
            Err(error) => {
                self.message = if saving_existing
                    && matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::ResourceBusy
                    )
                    && let Some(path) = self.path()
                {
                    format!(
                        "Save failed for {}. {error}\nUse Save As with an unused name to keep your edits.",
                        path.display()
                    )
                } else {
                    format!("Save failed: {error}")
                };
            }
        }
        if author_builder && let Some(ChangeKind::Arrangement(change)) = &outcome.change {
            // The Orchestra initializes the mode before handling DraftReplaced.
            cx.emit(BuilderAuthored(change.target.clone()));
        }
        if let Some(track) = authored_track
            && outcome.change.is_some()
            && let Some(document) = self.session.document()
        {
            let revision = document.track_instrument_revision(&track);
            self.track_builder_modes.insert((track, revision), true);
        }
        let sample_rate_changed = matches!(&outcome.change, Some(ChangeKind::ProjectProperties))
            && old_sample_rate != self.transport().map(Transport::score_sample_rate);
        let added_clip = match &outcome.change {
            Some(ChangeKind::Selection(blue_data::project::SelectionChange::Added { targets })) => {
                targets
                    .first()
                    .filter(|target| target.starts_with("clip:"))
                    .cloned()
            }
            _ => None,
        };
        let added_media = added_clip.as_deref().and_then(|target| {
            self.history()?
                .document()
                .audio_clip_path(target)
                .map(str::to_owned)
        });
        // A Track header shows the name of its instrument.
        let renamed_track = matches!(
            &outcome.change,
            Some(ChangeKind::Arrangement(change)) if change.target.starts_with("layer:")
        );
        // Global Score can be one part of a combined text history entry.
        // Compare the effective clock in either replay direction.
        let clock_changed =
            previous_clock != self.transport().and_then(Transport::track_audio_clock);
        if sample_rate_changed
            || clock_changed
            || renamed_track
            || matches!(
                &outcome.change,
                Some(
                    ChangeKind::Layer
                        | ChangeKind::ScoreTiming
                        | ChangeKind::MixerAndScore
                        | ChangeKind::ObjectProperties
                        | ChangeKind::SoundObject
                        | ChangeKind::Freeze { .. }
                        | ChangeKind::AudioClip
                        | ChangeKind::AudioClipMedia { .. }
                        | ChangeKind::AudioAssetsRelinked
                        | ChangeKind::Placement
                        | ChangeKind::AutomationRange {
                            placements: true,
                            ..
                        }
                        | ChangeKind::Structure(_)
                        | ChangeKind::Selection(_)
                )
            )
        {
            cx.emit(ScoreChanged { added_clip });
        }
        if matches!(
            &outcome.change,
            Some(
                ChangeKind::Automation
                    | ChangeKind::AutomationRange { points: true, .. }
                    | ChangeKind::Arrangement(_)
                    | ChangeKind::Text {
                        instrument: true,
                        ..
                    }
                    | ChangeKind::Mixer
                    | ChangeKind::MixerAndScore
                    | ChangeKind::Layer
                    | ChangeKind::ObjectProperties
                    | ChangeKind::Placement
                    | ChangeKind::Structure(_)
                    | ChangeKind::Selection(_)
            )
        ) {
            cx.emit(AutomationCatalogChanged);
        }
        if matches!(outcome.change, Some(ChangeKind::ProjectOpcode))
            && let Some(history) = self.history()
        {
            self.opcode_revision = history.document().revision();
        }
        let changed = outcome.change.is_some();
        // Only publication under a new path changes document identity.
        // Local edits can originate in an auxiliary window.
        if retargeted {
            self.identify(window, cx);
        }
        if matches!(outcome.change, Some(ChangeKind::AudioAssetsRelinked)) {
            self.invalidate_repaired_media();
        }
        let media_paths = match &outcome.change {
            Some(ChangeKind::AudioClipMedia { previous, current }) => {
                Some([previous.as_str(), current.as_str()])
            }
            None | Some(ChangeKind::SoundObject) => relink_path.as_deref().map(|path| [path, path]),
            _ => added_media.as_deref().map(|path| [path, path]),
        };
        // An explicit same-path repair may replace bytes outside the document.
        // Revoke any pending render even though the XML revision did not move.
        if !changed && media_paths.is_some() {
            // A running pass keeps the media it opened. History sees no
            // change, so say that the next one will differ.
            self.media_repaired = true;
            let document = self.history().map(|history| history.document());
            reconcile(
                cx,
                document.map(|d| (d, blue_data::project::LiveEdit::Compiled)),
            );
            self.generated(None);
            cx.notify();
        }
        if changed || retargeted || media_paths.is_some() {
            self.media_edited(media_paths, cx);
        }
        if changed || retargeted {
            let shared = matches!(
                outcome.change,
                Some(ChangeKind::Selection(
                    blue_data::project::SelectionChange::SharedDefinition { .. }
                ))
            );
            if !shared
                && matches!(
                    outcome.change,
                    Some(
                        ChangeKind::Structure(blue_data::project::StructureChange::Added { .. })
                            | ChangeKind::Selection(_)
                            | ChangeKind::Freeze { .. }
                            | ChangeKind::Placement
                    )
                )
            {
                self.inspection = None;
                self.track_clip = None;
            } else if changed {
                if self.track_clip.as_ref().is_some_and(|id| {
                    self.history()
                        .and_then(|h| h.document().audio_clip_path(id))
                        .is_none()
                }) {
                    self.track_clip = None;
                }
                self.refresh_inspection(outcome.change.as_ref());
            }
            match &outcome.change {
                Some(ChangeKind::Structure(change)) => self.reconcile_structure(change, window, cx),
                Some(ChangeKind::Freeze { .. }) => {
                    self.restore_score_selection(outcome.previous_editor, window, cx)
                }
                Some(ChangeKind::Selection(_)) if !shared => {
                    self.restore_edited_selection(outcome.previous_editor, window, cx)
                }
                Some(ChangeKind::Placement)
                    if self
                        .score_selection()
                        .first()
                        .is_some_and(|id| self.selected_score() != Some(id.as_str())) =>
                {
                    self.restore_score_selection(outcome.previous_editor, window, cx)
                }
                Some(ChangeKind::Arrangement(change))
                    if change.action == ArrangementActionKind::Replace =>
                {
                    self.reset_replaced_instrument(&change.target, window, cx);
                }
                // Only this Track's text changed. The caller drops its
                // buffers on success. Keep all other inputs, local undo,
                // selection and composition in their original entities.
                _ if closing_track => {
                    if let (Some(draft), Some(document)) =
                        (&mut self.draft, self.session.document())
                    {
                        draft.base.revision = document.revision();
                    }
                }
                _ if idle => self.refresh_text_draft(window, cx),
                _ => self.reset_draft(window, cx),
            }
        }
        changed || retargeted
    }
}
