use super::{
    file::ProjectFile,
    playback::{PlaybackScope, PlaybackSnapshot},
};
use crate::history::{CommandError, ProjectHistory};
use blue_data::project::{
    ChangeKind, ClojureDependency, InstrumentEdit, InstrumentTarget, MarkerState, ProjectCodePatch,
    ProjectDocument, ProjectEdit, ProjectOperation, ProjectPatch, ScoreTarget, ScriptKind,
    Transport,
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

/// Map only fixed compiler diagnostics. A longer string could contain
/// user-authored text, including a literal copy of the diagnostic.
pub(crate) fn compile_diagnostic(message: String) -> String {
    if message == "/blueData/mixer: Unknown mixer subchannel." {
        "/blueData/mixer: Unknown mixer Subchannel.".into()
    } else {
        message
    }
}

enum Project {
    Editable(Box<ProjectHistory>),
    ReadOnly(Box<ProjectDocument>),
    LoadFailure,
}

pub(super) enum PreviousEditor<'a> {
    Score(&'a str),
    Clip(&'a String),
}

pub(super) enum Edit<'a> {
    Text {
        base: &'a ProjectPatch,
        title: String,
        score: String,
        instrument: Option<InstrumentEdit>,
        code: Vec<ProjectCodePatch>,
        /// Text of open Track instrument editors, as saved and as typed.
        tracks: Vec<(InstrumentEdit, InstrumentEdit)>,
    },
    Operation(ProjectOperation, &'static str, Option<PreviousEditor<'a>>),
    Undo,
    Redo,
    /// An MCP tool's edit of a copy of the current document.
    Tool(Box<blue_host::mcp::edit::Applied>),
}

pub(super) enum Save<'a> {
    Existing,
    New(&'a Path),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Publication {
    Skipped,
    Saved,
    Retargeted,
}

pub(super) struct Outcome {
    pub(super) change: Option<ChangeKind>,
    pub(super) previous_editor: Option<String>,
    pub(super) publication: io::Result<Publication>,
}

#[derive(Clone)]
pub(crate) enum SourceDirectory {
    Import(PathBuf),
}

impl SourceDirectory {
    fn runtime(&self) -> &Path {
        match self {
            Self::Import(path) => path,
        }
    }

    pub(crate) fn save_changes_base(&self, path: &Path) -> io::Result<bool> {
        let destination = path
            .parent()
            .ok_or_else(|| io::Error::other("Choose a project folder."))?
            .canonicalize()?;
        Ok(destination != self.runtime())
    }
}

/// Why a kind of script may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grant {
    /// A launch option, for this run.
    Launch,
    /// Until the project is closed.
    Once,
    /// Remembered for this file and these scripts.
    Always,
}

/// Explicit permission to download and load one exact ordered list of Clojure libraries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClojureLibraryGrant {
    pub grant: Grant,
    pub fingerprint: String,
    pub dependencies: Vec<ClojureDependency>,
}

pub(crate) struct ProjectSession {
    project: Project,
    file: ProjectFile,
    source_directory: Option<SourceDirectory>,
    /// What the user allowed, indexed by `ScriptKind`.
    grants: [Option<Grant>; 3],
    /// Fingerprint of `ScriptKind::External` when the active grant was issued.
    external_grant_fingerprint: Option<String>,
    /// Permission for the project's exact ordered Clojure dependency list.
    clojure_libraries: Option<ClojureLibraryGrant>,
    /// The helper, only while Java is allowed and one was found.
    java: Option<blue_host::JavaConfig>,
    user_python_lib: Option<PathBuf>,
    /// Where `--java-jar` said the helper is. It grants nothing by itself.
    launch_jar: Option<PathBuf>,
    /// The file's canonical path, kept for while the file is missing.
    canonical: Option<PathBuf>,
    /// Fingerprints of the file as loaded or last saved (single source of truth).
    pub(super) on_disk: Option<[String; 3]>,
    pub(super) clojure_libraries_on_disk: Option<String>,
    /// The file's scripts no longer match what was always allowed.
    pub(super) changed: [bool; 3],
    pub(super) clojure_libraries_changed: bool,
    pub(super) audio_root: Option<PathBuf>,
    pub(super) audio_revoked: Arc<AtomicBool>,
    audio_from_launch: bool,
    pub(super) transport: Option<Transport>,
    pub(super) markers: Option<MarkerState>,
    pub(super) targets: Vec<ScoreTarget>,
    pub(super) selected: Vec<String>,
    pub(super) instruments: Vec<InstrumentTarget>,
    pub(super) diagnostics: Vec<String>,
    pub(super) warnings: usize,
    pub(super) csd: Option<Arc<str>>,
    pub(super) generation_revision: u64,
}

impl ProjectSession {
    pub(crate) fn open(
        path: PathBuf,
        editable: bool,
        jar: Option<PathBuf>,
        audio_root: Option<PathBuf>,
    ) -> Self {
        let (file, xml) = ProjectFile::open(path);
        Self::from_xml(file, xml, editable, jar, audio_root, None)
    }

    pub(super) fn untitled(xml: &str) -> Self {
        Self::from_xml(
            ProjectFile::default(),
            Ok(xml.into()),
            true,
            None,
            None,
            None,
        )
    }

    /// The path in a recovery header is only a label. Never use it to
    /// resolve media or restore a user's previous runtime permissions.
    pub(crate) fn recovered(xml: String) -> Result<Self, String> {
        let mut session = Self::from_xml(ProjectFile::default(), Ok(xml), true, None, None, None);
        if let Project::Editable(history) = &mut session.project {
            history
                .document()
                .project()
                .ok_or("No project in recovery copy.")?
                .checked_save_xml()?;
            history.require_save_as();
            Ok(session)
        } else {
            Err("Cannot read this recovery copy.".into())
        }
    }

    pub(crate) fn from_source(
        xml: String,
        source_directory: PathBuf,
    ) -> std::result::Result<Self, String> {
        Self::from_unsaved(xml, SourceDirectory::Import(source_directory))
    }

    fn from_unsaved(xml: String, source: SourceDirectory) -> std::result::Result<Self, String> {
        let session = Self::from_xml(
            ProjectFile::default(),
            Ok(xml),
            true,
            None,
            None,
            Some(source),
        );
        let Some(document) = session
            .history()
            .and_then(|history| history.document().project())
        else {
            return Err(session.diagnostics.join("\n"));
        };
        // Imported shorthand can expand past the reader's limits on save.
        // Reject that before opening an unsaved project with no undo history.
        document.checked_save_xml()?;
        Ok(session)
    }

    fn from_xml(
        file: ProjectFile,
        xml: io::Result<String>,
        editable: bool,
        jar: Option<PathBuf>,
        audio_root: Option<PathBuf>,
        source_directory: Option<SourceDirectory>,
    ) -> Self {
        let mut session = Self {
            project: Project::LoadFailure,
            file,
            source_directory,
            grants: [None; 3],
            external_grant_fingerprint: None,
            clojure_libraries: None,
            java: None,
            user_python_lib: None,
            launch_jar: None,
            canonical: None,
            on_disk: None,
            clojure_libraries_on_disk: None,
            changed: [false; 3],
            clojure_libraries_changed: false,
            audio_root: None,
            audio_revoked: Arc::default(),
            audio_from_launch: audio_root.is_some(),
            transport: None,
            markers: None,
            targets: vec![],
            selected: vec![],
            instruments: vec![],
            diagnostics: vec![],
            warnings: 0,
            csd: None,
            generation_revision: 0,
        };
        let xml = match xml {
            Ok(xml) => xml,
            Err(error) => {
                session
                    .diagnostics
                    .push(format!("Cannot read project: {error}"));
                return session;
            }
        };
        let source = session
            .path()
            .map_or_else(|| "Untitled".into(), |p| p.display().to_string());
        // A later save persists newly allocated parameter IDs. Give each
        // load a fresh namespace across processes and repeated opens.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let prefix = format!(
            "gpui-{timestamp}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut document = ProjectDocument::default();
        let report = document.load_xml(&xml, &source, &prefix);
        for diagnostic in report.diagnostics {
            let issue = diagnostic.issue;
            let mut location = issue.path;
            if let Some(line) = issue.line {
                location.push_str(&format!(" at line {line}"));
                if let Some(column) = issue.column {
                    location.push_str(&format!(", column {column}"));
                }
            }
            if let Some(value) = issue.value {
                location.push_str(&format!(" = {value:?}"));
            }
            session.diagnostics.push(format!(
                "{} · {} · {}\n{} {}",
                issue.severity, issue.code, location, issue.message, issue.recovery
            ));
        }
        if !report.ok {
            return session;
        }
        session.canonical = session.path().and_then(|path| path.canonicalize().ok());
        session.on_disk = session.path().is_some().then(|| {
            ScriptKind::ALL.map(|kind| blue_host::script_fingerprint(&document.script_source(kind)))
        });
        session.clojure_libraries_on_disk = session
            .path()
            .is_some()
            .then(|| blue_host::script_fingerprint(&document.clojure_dependencies_source()));
        if let (Some(jar), Some(directory)) = (jar, session.directory()) {
            session.java = Some(blue_host::JavaConfig::new(&jar, directory));
            session.grants[ScriptKind::Java as usize] = Some(Grant::Launch);
            session.launch_jar = Some(jar);
        }
        session.audio_root = audio_root;
        session.warnings = session.diagnostics.len();
        session.project = if editable {
            Project::Editable(Box::new(if session.source_directory.is_some() {
                ProjectHistory::unsaved(document)
            } else {
                ProjectHistory::new(document)
            }))
        } else {
            Project::ReadOnly(Box::new(document))
        };
        session.refresh(None);
        session
    }

    pub(crate) fn recovery_base(&self) -> Option<Arc<str>> {
        self.file.published_xml.clone()
    }

    pub(super) fn path(&self) -> Option<&Path> {
        self.file.path()
    }

    /// The identity of the file for a remembered permission.
    pub(super) fn canonical_path(&self) -> Option<&Path> {
        self.canonical.as_deref()
    }

    pub(super) fn directory(&self) -> Option<&Path> {
        self.path()
            .and_then(Path::parent)
            .or_else(|| self.source_directory.as_ref().map(SourceDirectory::runtime))
    }

    pub(super) fn save_directory(&self) -> Option<&Path> {
        self.path()
            .and_then(Path::parent)
            .or_else(|| self.source_directory.as_ref().map(SourceDirectory::runtime))
    }

    pub(super) fn source_directory(&self) -> Option<SourceDirectory> {
        self.source_directory.clone()
    }

    #[cfg(test)]
    pub(super) fn set_test_byte_limit(&mut self, bytes: usize) {
        let Project::Editable(history) = &mut self.project else {
            panic!()
        };
        history.set_test_byte_limit(bytes);
    }

    pub(super) fn protect_invalid_xml(&mut self) {
        if let Project::Editable(history) = &mut self.project {
            history.protect_invalid_xml();
        }
    }

    pub(super) fn allow_reset(&mut self, reset: crate::history::Reset) {
        if let Project::Editable(history) = &mut self.project {
            history.allow_reset(reset);
        }
    }

    pub(super) fn history(&self) -> Option<&ProjectHistory> {
        match &self.project {
            Project::Editable(history) => Some(history),
            _ => None,
        }
    }

    pub(super) fn document(&self) -> Option<&ProjectDocument> {
        match &self.project {
            Project::Editable(history) => Some(history.document()),
            Project::ReadOnly(document) => Some(document),
            Project::LoadFailure => None,
        }
    }

    pub(super) fn authorize_javascript(&mut self) {
        if self.document().is_some() && self.path().is_some() {
            self.grants[ScriptKind::JavaScript as usize] = Some(Grant::Launch);
            self.replace_generation(None);
        }
    }

    fn external_grant_valid(&self) -> bool {
        let Some(expected) = self.external_grant_fingerprint.as_deref() else {
            return false;
        };
        self.document().is_some_and(|doc| {
            blue_host::script_fingerprint(&doc.script_source(ScriptKind::External)) == expected
        })
    }

    pub(super) fn external_grant_fingerprint(&self) -> Option<&str> {
        self.external_grant_fingerprint.as_deref()
    }

    pub(super) fn grant(&self, kind: ScriptKind) -> Option<Grant> {
        if kind == ScriptKind::External && !self.external_grant_valid() {
            return None;
        }
        self.grants[kind as usize]
    }

    pub(super) fn clojure_libraries_grant(&self) -> Option<Grant> {
        let entry = self.clojure_libraries.as_ref()?;
        let deps = self.document()?.clojure_dependencies();
        (!deps.is_empty() && entry.dependencies == deps).then_some(entry.grant)
    }

    pub(super) fn clojure_libraries_grant_entry(&self) -> Option<&ClojureLibraryGrant> {
        self.clojure_libraries.as_ref()
    }

    pub(super) fn can_run_clojure_libraries(&self) -> bool {
        self.document()
            .is_none_or(|doc| doc.clojure_dependencies().is_empty())
            || self.clojure_libraries_grant().is_some()
    }

    pub(super) fn allow_clojure_libraries(
        &mut self,
        grant: Grant,
        fingerprint: String,
        dependencies: Vec<ClojureDependency>,
    ) {
        if self.document().is_some_and(|doc| {
            !dependencies.is_empty() && doc.clojure_dependencies() == dependencies.as_slice()
        }) {
            self.clojure_libraries = Some(ClojureLibraryGrant {
                grant,
                fingerprint,
                dependencies,
            });
            self.clojure_libraries_changed = false;
            self.refresh(None);
        }
    }

    pub(super) fn withdraw_clojure_libraries(&mut self) {
        if self.clojure_libraries.take().is_some() {
            self.refresh(None);
        }
    }

    /// Whether a script of this kind can run now.
    pub(super) fn can_run(&self, kind: ScriptKind) -> bool {
        self.grant(kind).is_some() && (kind != ScriptKind::Java || self.java.is_some())
    }

    /// The caller takes this from the user. Java also needs `use_helper`.
    pub(super) fn allow(&mut self, kind: ScriptKind, grant: Grant) {
        if let Some(document) = self.document() {
            if kind == ScriptKind::External {
                self.external_grant_fingerprint = Some(blue_host::script_fingerprint(
                    &document.script_source(ScriptKind::External),
                ));
            }
            self.grants[kind as usize] = Some(grant);
            self.refresh(None);
        }
    }

    /// Capture the preference once on activation, including an explicit launch grant.
    pub(super) fn set_user_python_lib(&mut self, folder: Option<PathBuf>) {
        if let Some(config) = &mut self.java {
            config.user_python_lib.clone_from(&folder);
        }
        self.user_python_lib = folder;
    }

    pub(super) fn use_helper(&mut self, jar: &Path) {
        if self.grant(ScriptKind::Java).is_some() && self.java.is_none() {
            let directory = self
                .directory()
                .map_or_else(std::env::temp_dir, Path::to_path_buf);
            let mut config = blue_host::JavaConfig::new(jar, &directory);
            config.user_python_lib.clone_from(&self.user_python_lib);
            self.java = Some(config);
            self.refresh(None);
        }
    }

    pub(super) fn withdraw(&mut self, kind: ScriptKind) {
        if kind == ScriptKind::External {
            self.external_grant_fingerprint = None;
        }
        if self.grants[kind as usize].take().is_some() {
            if kind == ScriptKind::Java {
                self.java = None;
            }
            self.refresh(None);
        }
    }

    pub(super) fn launch_jar(&self) -> Option<&Path> {
        self.launch_jar.as_deref()
    }

    pub(super) fn set_launch_jar(&mut self, jar: Option<PathBuf>) {
        self.launch_jar = jar;
    }

    pub(super) fn java_enabled(&self) -> bool {
        self.java.is_some()
    }

    pub(super) fn java_config(&self) -> Option<&blue_host::JavaConfig> {
        self.java.as_ref()
    }

    pub(super) fn java_config_for(&self, clojure: bool) -> Option<blue_host::JavaConfig> {
        let mut config = self.java.clone()?;
        if clojure && self.can_run_clojure_libraries() {
            let deps = self
                .document()
                .map(ProjectDocument::clojure_dependencies)
                .unwrap_or(&[]);
            if !deps.is_empty() {
                config.clojure_dependencies = deps.to_vec();
            }
        }
        Some(config)
    }

    pub(super) fn javascript_enabled(&self) -> bool {
        self.grants[ScriptKind::JavaScript as usize].is_some()
    }

    pub(super) fn external_enabled(&self) -> bool {
        self.grant(ScriptKind::External).is_some()
    }

    pub(super) fn launch_audio_root(&self) -> Option<PathBuf> {
        self.audio_root.clone().filter(|_| self.audio_from_launch)
    }

    pub(super) fn grant_audio_folder(&mut self, root: PathBuf) {
        // Save As may have revoked a previous grant. Never re-enable its workers.
        self.audio_revoked.store(true, Ordering::Release);
        self.audio_revoked = Arc::default();
        self.audio_from_launch = false;
        self.audio_root = Some(root);
        self.replace_generation(None);
    }

    pub(super) fn host_enabled(&self) -> bool {
        self.javascript_enabled()
            || self.java_enabled()
            || self.external_enabled()
            || self.audio_root.is_some()
    }

    pub(super) fn host_options(&self) -> Option<blue_host::Options> {
        self.host_enabled().then(|| blue_host::Options {
            java: self.java_config_for(true),
            javascript: self.javascript_enabled(),
            external: self.external_enabled(),
            project_dir: self.directory().map(Path::to_path_buf),
            audio_root: self.audio_root.clone(),
            audio_revoked: self.audio_revoked.clone(),
            ..Default::default()
        })
    }

    #[cfg(test)]
    pub(super) fn host_snapshot(&self) -> Option<(blue_host::Options, ProjectDocument)> {
        Some((self.host_options()?, self.document()?.clone()))
    }

    pub(super) fn playback_scope(&self) -> Option<PlaybackScope> {
        Some(PlaybackScope {
            transport: self.transport.as_ref()?.patch.clone(),
            directory: self.directory().map(Path::to_path_buf),
        })
    }

    pub(super) fn playback_snapshot(&self) -> Option<PlaybackSnapshot> {
        let document = self.document()?;
        Some(PlaybackSnapshot {
            scope: self.playback_scope()?,
            document: document.clone(),
            host: self.host_options(),
            emit_metering: PlaybackSnapshot::metering_requested(document),
        })
    }

    // The Player matches the run's cancellation token before delivering host output.
    pub(super) fn generated(&mut self, result: Option<Result<&str, &str>>) {
        match result {
            Some(Ok(csd)) => self.replace_generation(Some(Ok(csd.into()))),
            Some(Err(e)) => self.replace_generation(Some(Err(e.into()))),
            None => self.replace_generation(None),
        }
    }

    fn replace_generation(&mut self, result: Option<Result<Arc<str>, String>>) {
        // Grants, media repair and host completion can change the preview
        // (including its error or waiting state) without a document edit.
        self.generation_revision += 1;
        self.csd = None;
        self.diagnostics.truncate(self.warnings);
        match result {
            Some(Ok(csd)) => self.csd = Some(csd),
            Some(Err(error)) => {
                let message = compile_diagnostic(error);
                self.diagnostics
                    .push(format!("Cannot generate CSD: {message}"));
            }
            None => {}
        }
    }

    fn refresh(&mut self, change: Option<&ChangeKind>) {
        let document = self.document().unwrap();
        let transport = document.transport();
        let markers = document.marker_state();
        // A text change affects only the corresponding editor lists. Every
        // transport snapshot carries a revision, including after undo.
        let targets = matches!(
            change,
            None | Some(
                ChangeKind::Text { score: true, .. }
                    | ChangeKind::ScoreTiming
                    | ChangeKind::ObjectProperties
                    | ChangeKind::Freeze { .. }
                    | ChangeKind::Structure(_)
                    | ChangeKind::Selection(_)
            )
        )
        .then(|| document.score_targets());
        let instruments = matches!(
            change,
            None | Some(
                ChangeKind::Arrangement(_)
                    | ChangeKind::Text {
                        instrument: true,
                        ..
                    }
            )
        )
        .then(|| document.instrument_targets());
        let generated = (!self.host_enabled())
            .then(|| document.to_csd().map(Arc::from).map_err(|e| e.to_string()));
        self.transport = transport;
        self.markers = markers;
        if let Some(targets) = targets {
            self.targets = targets;
        }
        if let Some(instruments) = instruments {
            self.instruments = instruments;
        }
        self.replace_generation(generated);
    }

    #[cfg(test)]
    pub(super) fn execute(
        &mut self,
        edit: Edit<'_>,
        save: Option<Save<'_>>,
        mut stop: impl FnMut(),
    ) -> Result<Outcome, CommandError> {
        self.execute_with_playback(edit, save, |_| stop())
    }

    pub(super) fn execute_with_playback(
        &mut self,
        edit: Edit<'_>,
        save: Option<Save<'_>>,
        mut reconcile: impl FnMut(Option<(&ProjectDocument, blue_data::project::LiveEdit)>),
    ) -> Result<Outcome, CommandError> {
        let Project::Editable(history) = &mut self.project else {
            return Err(CommandError::ReadOnly);
        };
        let undo = matches!(edit, Edit::Undo);
        let tool = match &edit {
            Edit::Tool(applied) => Some(applied.silent),
            _ => None,
        };
        if tool.is_some() {
            history.finish_publication();
        }
        let change = match edit {
            Edit::Text {
                base,
                title,
                score,
                instrument,
                code,
                tracks,
            } => {
                let kind = instrument.as_ref().and_then(|edit| {
                    self.instruments
                        .iter()
                        .find(|row| row.id == edit.target)
                        .map(|row| row.kind)
                });
                history.commit_drafts(
                    base,
                    ProjectEdit {
                        title: Some(title),
                        score_text: (base.target.is_some() || !score.is_empty()).then_some(score),
                        instrument,
                    },
                    kind,
                    code,
                    tracks,
                )
            }
            Edit::Operation(operation, label, editor) => {
                let (selection, score_editor) = match editor {
                    Some(PreviousEditor::Clip(id)) => (std::slice::from_ref(id), None),
                    Some(PreviousEditor::Score(id)) => (self.selected.as_slice(), Some(id)),
                    None => (self.selected.as_slice(), None),
                };
                history.perform(operation, label, selection, score_editor)
            }
            Edit::Undo => history.travel(false),
            Edit::Redo => history.travel(true),
            Edit::Tool(edit) => history.adopt(edit.document, edit.inverse, edit.kinds, edit.label),
        };
        let change = change.inspect_err(|_| history.finish_publication())?;
        let mut previous_editor = None;
        if change.is_some()
            && let Some((selected, editor)) = history.selection_after(undo)
        {
            self.selected = selected.to_vec();
            previous_editor = editor.map(str::to_owned);
        }
        let committed = change.is_some();
        if committed {
            // Any edit that changes Clojure dependencies or External commands/text
            // away from the granted snapshot immediately clears the grant so
            // neither subsequent edits nor undo can reuse or resurrect it.
            if self.clojure_libraries.as_ref().is_some_and(|grant| {
                history.document().clojure_dependencies() != grant.dependencies.as_slice()
            }) {
                self.clojure_libraries = None;
            }
            if self.grants[ScriptKind::External as usize].is_some() {
                let valid = self
                    .external_grant_fingerprint
                    .as_deref()
                    .is_some_and(|expected| {
                        blue_host::script_fingerprint(
                            &history.document().script_source(ScriptKind::External),
                        ) == expected
                    });
                if !valid {
                    self.grants[ScriptKind::External as usize] = None;
                    self.external_grant_fingerprint = None;
                }
            }
            // No edit stops playback. What no live rule covers waits for
            // the next Play.
            let live = history.live_change(undo).or(match tool {
                Some(true) => Some(blue_data::project::LiveEdit::Stored),
                _ => Some(blue_data::project::LiveEdit::Compiled),
            });
            history.finish_publication();
            self.replace_generation(None);
            reconcile(self.document().zip(live));
        } else {
            history.finish_publication();
        }
        let before = self.canonical.clone();
        let publication = match save {
            Some(save) => self.publish(save),
            None => Ok(Publication::Skipped),
        };
        let retargeted = matches!(publication, Ok(Publication::Retargeted));
        if matches!(
            publication,
            Ok(Publication::Saved | Publication::Retargeted)
        ) {
            self.canonical = self.path().and_then(|path| path.canonicalize().ok());
        }
        if retargeted {
            self.source_directory = None;
            // Saving over the same file keeps its permissions.
            if before.is_none() || self.canonical != before {
                self.java = None;
                self.grants = [None; 3];
                self.external_grant_fingerprint = None;
                self.clojure_libraries = None;
                self.changed = [false; 3];
                self.clojure_libraries_changed = false;
            }
            // A running reader may finish its captured bytes. Retired workers
            // must not reopen the old folder, even on a same-directory Save As.
            self.audio_revoked.store(true, Ordering::Release);
            self.audio_root = None;
            if !committed {
                self.replace_generation(None);
                // Saving never stops playback.
                reconcile(
                    self.document()
                        .map(|document| (document, blue_data::project::LiveEdit::Stored)),
                );
            }
        }
        if committed || retargeted {
            self.refresh(change.as_ref());
        }
        Ok(Outcome {
            previous_editor,
            change,
            publication,
        })
    }

    fn publish(&mut self, save: Save<'_>) -> io::Result<Publication> {
        if let Save::New(path) = &save
            && let Some(source) = &self.source_directory
        {
            source.save_changes_base(path)?;
        }
        let Project::Editable(history) = &mut self.project else {
            unreachable!("Only editable sessions publish project files");
        };
        if matches!(save, Save::Existing) {
            if self.file.path().is_none() {
                return Err(io::Error::other("Choose a filename first."));
            }
            if !history.dirty() {
                return Ok(Publication::Skipped);
            }
        }
        let state = history.state();
        let xml = history
            .document()
            .project()
            .unwrap()
            .checked_save_xml()
            .inspect_err(|_| history.protect_invalid_xml())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let publication = match save {
            Save::Existing => {
                self.file.save(xml)?;
                Publication::Saved
            }
            Save::New(path) => {
                self.file.save_new(path, xml)?;
                Publication::Retargeted
            }
        };
        history.mark_saved(state);
        Ok(publication)
    }
}

#[cfg(test)]
mod tests;
