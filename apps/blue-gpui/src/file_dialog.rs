//! Single entry point for native open/save dialogs.
//!
//! On macOS, dialogs use AppKit `NSOpenPanel` and `NSSavePanel` directly as
//! window-modal sheets via `beginSheetModalForWindow:completionHandler:`
//! (falling back to `beginWithCompletionHandler:` when no parent `NSWindow`
//! exists), without `rfd`'s `CGShieldingWindowLevel()` elevation that hangs
//! `Cmd+Shift+G`. On Linux and Windows, dialogs use `rfd`.
//!
//! No other production file in `apps/blue-gpui/src/` calls GPUI's path prompts
//! or references `rfd`, `NSOpenPanel`, or `NSSavePanel`. In `#[cfg(test)]`,
//! requests delegate to GPUI's simulated prompts and are recorded for
//! descriptor assertions.

use gpui_kit::{App, Global, Task, Window};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[cfg(not(test))]
use gpui_kit::AppContext as _;
#[cfg(test)]
use gpui_kit::PathPromptOptions;
use gpui_kit::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    OpenFile,
    OpenFiles,
    OpenFolder,
    SaveFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Filter {
    pub(crate) name: &'static str,
    pub(crate) extensions: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Category {
    Project,
    CsoundSource,
    Midi,
    JavaHelper,
    Audio,
    Scale,
    SoundFont,
    Instrument,
    Sysex,
    Opcode,
    Preset,
    SoundObject,
    CodeRepository,
    Library,
    LibraryDirectory,
    BsbFile,
    RenderOutput,
    CsdExport,
}

/// Static metadata describing a dialog independent of runtime paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    pub(crate) kind: Kind,
    pub(crate) title: &'static str,
    pub(crate) filters: &'static [Filter],
    pub(crate) all_files: bool,
    pub(crate) category: Category,
}

impl Spec {
    pub(crate) fn request<'a>(self) -> Request<'a> {
        Request {
            spec: self,
            starting_folder: None,
            project_folder: None,
            suggested_name: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Request<'a> {
    pub(crate) spec: Spec,
    /// Explicit starting path (current file's parent dir, directory, or save dir).
    pub(crate) starting_folder: Option<PathBuf>,
    /// Active saved project directory (fallback for open dialogs).
    pub(crate) project_folder: Option<PathBuf>,
    /// Suggested file name for `Kind::SaveFile`.
    pub(crate) suggested_name: Option<&'a str>,
}

impl<'a> Request<'a> {
    pub(crate) fn starting_folder(mut self, folder: Option<PathBuf>) -> Self {
        self.starting_folder = folder;
        self
    }

    pub(crate) fn project_folder(mut self, folder: Option<PathBuf>) -> Self {
        self.project_folder = folder;
        self
    }

    pub(crate) fn suggested_name(mut self, name: Option<&'a str>) -> Self {
        self.suggested_name = name;
        self
    }
}

// ── Shared filter slices ──────────────────────────────────────────────────────

const BLUE_PROJECT_FILTERS: &[Filter] = &[Filter {
    name: "Blue Project",
    extensions: &["blue"],
}];
const CSD_OPEN_FILTERS: &[Filter] = &[Filter {
    name: "CSD File (*.csd)",
    extensions: &["csd"],
}];
const ORC_OPEN_FILTERS: &[Filter] = &[Filter {
    name: "Csound ORC File (*.orc)",
    extensions: &["orc"],
}];
const SCO_OPEN_FILTERS: &[Filter] = &[Filter {
    name: "Csound SCO File (*.sco)",
    extensions: &["sco"],
}];
const CSD_SAVE_FILTERS: &[Filter] = &[Filter {
    name: "CSD Files",
    extensions: &["csd"],
}];
const MIDI_FILTERS: &[Filter] = &[Filter {
    name: "MIDI File (*.mid, *.midi)",
    extensions: &["mid", "midi"],
}];
const JAR_FILTERS: &[Filter] = &[Filter {
    name: "JAR File",
    extensions: &["jar"],
}];
const WAV_FILTERS: &[Filter] = &[Filter {
    name: "WAV Audio",
    extensions: &["wav"],
}];
const WAV_SAVE_FILTERS: &[Filter] = &[Filter {
    name: "WAV",
    extensions: &["wav"],
}];
const RENDER_DISK_FILTERS: &[Filter] = &[
    Filter {
        name: "WAV",
        extensions: &["wav"],
    },
    Filter {
        name: "AIFF",
        extensions: &["aif", "aiff", "aifc"],
    },
    Filter {
        name: "AU",
        extensions: &["au"],
    },
    Filter {
        name: "RAW",
        extensions: &["raw"],
    },
    Filter {
        name: "IRCAM",
        extensions: &["ircam"],
    },
    Filter {
        name: "W64",
        extensions: &["w64"],
    },
    Filter {
        name: "WAVEX",
        extensions: &["wavex"],
    },
    Filter {
        name: "SD2",
        extensions: &["sd2"],
    },
    Filter {
        name: "FLAC",
        extensions: &["flac"],
    },
    Filter {
        name: "OGG",
        extensions: &["ogg"],
    },
];
const SCALE_FILTERS: &[Filter] = &[Filter {
    name: "Scala Scale",
    extensions: &["scl"],
}];
const SOUNDFONT_FILTERS: &[Filter] = &[Filter {
    name: "SoundFont Files",
    extensions: &["sf2"],
}];
const INSTRUMENT_FILTERS: &[Filter] = &[Filter {
    name: "blue Instrument File",
    extensions: &["binstr"],
}];
const SYSEX_FILTERS: &[Filter] = &[Filter {
    name: "Yamaha DX7 SysEx (*.syx, *.dx7, *.bin)",
    extensions: &["syx", "dx7", "bin"],
}];
const BLUE_UDO_FILTERS: &[Filter] = &[Filter {
    name: "Blue UDO File",
    extensions: &["blueUDO"],
}];
const CSOUND_UDO_IMPORT_FILTERS: &[Filter] = &[Filter {
    name: "Csound File",
    extensions: &["udo", "inc", "orc", "csd"],
}];
const CSOUND_UDO_EXPORT_FILTERS: &[Filter] = &[Filter {
    name: "Csound UDO File",
    extensions: &["udo", "inc"],
}];
const PRESET_FILTERS: &[Filter] = &[Filter {
    name: "Preset file",
    extensions: &["preset"],
}];
const SOUND_OBJECT_EXPORT_FILTERS: &[Filter] = &[Filter {
    name: "Blue SoundObject XML",
    extensions: &["xml"],
}];
const CODE_REPOSITORY_FILTERS: &[Filter] = &[Filter {
    name: "Java Blue Code Repository XML",
    extensions: &["xml"],
}];
const LIBRARY_XML_FILTERS: &[Filter] = &[Filter {
    name: "Java Blue Library XML",
    extensions: &["xml"],
}];
const SQLITE_BACKUP_FILTERS: &[Filter] = &[Filter {
    name: "SQLite Database",
    extensions: &["sqlite", "db"],
}];

// ── Canonical dialog descriptors ──────────────────────────────────────────────

pub(crate) mod specs {
    use super::*;

    pub(crate) const JAVA_HELPER: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Choose Java Helper",
        filters: JAR_FILTERS,
        all_files: true,
        category: Category::JavaHelper,
    };

    pub(crate) const AUDIO_FILE_OBJECT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Browse Audio File",
        filters: WAV_FILTERS,
        all_files: false,
        category: Category::Audio,
    };

    pub(crate) const AUDIO_PLAYER: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Open Audio File",
        filters: WAV_FILTERS,
        all_files: false,
        category: Category::Audio,
    };

    pub(crate) const TRACK_AUDIO_ADD: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Add Audio Clip",
        filters: WAV_FILTERS,
        all_files: false,
        category: Category::Audio,
    };

    pub(crate) const TRACK_AUDIO_RELINK: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Relink Audio File",
        filters: WAV_FILTERS,
        all_files: false,
        category: Category::Audio,
    };

    pub(crate) const MISSING_AUDIO_REPLACE: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Choose Replacement File",
        filters: WAV_FILTERS,
        all_files: false,
        category: Category::Audio,
    };

    pub(crate) const SCALE: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Load .scl scale file",
        filters: SCALE_FILTERS,
        all_files: false,
        category: Category::Scale,
    };

    pub(crate) const RENDER_TO_DISK: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Render to Disk",
        filters: RENDER_DISK_FILTERS,
        all_files: true,
        category: Category::RenderOutput,
    };

    pub(crate) const RENDER_AND_PLAY: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Render to Disk and Play",
        filters: WAV_SAVE_FILTERS,
        all_files: false,
        category: Category::RenderOutput,
    };

    pub(crate) const RENDER_AND_OPEN: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Render to Disk and Open",
        filters: RENDER_DISK_FILTERS,
        all_files: true,
        category: Category::RenderOutput,
    };

    pub(crate) const EXPORT_CSD: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Generate CSD to File",
        filters: CSD_SAVE_FILTERS,
        all_files: false,
        category: Category::CsdExport,
    };

    pub(crate) const MCP_RENDER_FOLDER: Spec = Spec {
        kind: Kind::OpenFolder,
        title: "Select Output Folder for MCP WAV Render",
        filters: &[],
        all_files: false,
        category: Category::RenderOutput,
    };

    pub(crate) const LIBRARY_IMPORT: Spec = Spec {
        kind: Kind::OpenFiles,
        title: "Import Java Blue Library XML",
        filters: LIBRARY_XML_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const LIBRARY_IMPORT_DIR: Spec = Spec {
        kind: Kind::OpenFolder,
        title: "Import Java Blue Configuration Directory",
        filters: &[],
        all_files: false,
        category: Category::LibraryDirectory,
    };

    pub(crate) const LIBRARY_EXPORT_ALL: Spec = Spec {
        kind: Kind::OpenFolder,
        title: "Export All Java Blue Libraries",
        filters: &[],
        all_files: false,
        category: Category::LibraryDirectory,
    };

    pub(crate) const LIBRARY_RESTORE: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Restore Unified Library Backup",
        filters: SQLITE_BACKUP_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const LIBRARY_EXPORT_INSTRUMENT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Instrument Library",
        filters: LIBRARY_XML_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const LIBRARY_EXPORT_UDO: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export UDO Library",
        filters: LIBRARY_XML_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const LIBRARY_EXPORT_SOUND_OBJECT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export SoundObject Library",
        filters: LIBRARY_XML_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const LIBRARY_EXPORT_EFFECT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Effect Library",
        filters: LIBRARY_XML_FILTERS,
        all_files: false,
        category: Category::Library,
    };

    pub(crate) const SYSEX_IMPORT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Yamaha DX7 SysEx File",
        filters: SYSEX_FILTERS,
        all_files: true,
        category: Category::Sysex,
    };

    pub(crate) const INSTRUMENT_IMPORT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Instrument",
        filters: INSTRUMENT_FILTERS,
        all_files: false,
        category: Category::Instrument,
    };

    pub(crate) const INSTRUMENT_EXPORT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Instrument",
        filters: INSTRUMENT_FILTERS,
        all_files: false,
        category: Category::Instrument,
    };

    pub(crate) const BSB_FILE: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Select File",
        filters: &[],
        all_files: true,
        category: Category::BsbFile,
    };

    pub(crate) const PRESET_IMPORT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Presets",
        filters: PRESET_FILTERS,
        all_files: false,
        category: Category::Preset,
    };

    pub(crate) const PRESET_EXPORT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Presets",
        filters: PRESET_FILTERS,
        all_files: false,
        category: Category::Preset,
    };

    pub(crate) const SOUNDFONT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Choose SoundFont File",
        filters: SOUNDFONT_FILTERS,
        all_files: true,
        category: Category::SoundFont,
    };

    pub(crate) const CODE_REPOSITORY_IMPORT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Code Repository",
        filters: CODE_REPOSITORY_FILTERS,
        all_files: false,
        category: Category::CodeRepository,
    };

    pub(crate) const CODE_REPOSITORY_EXPORT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Code Repository",
        filters: CODE_REPOSITORY_FILTERS,
        all_files: false,
        category: Category::CodeRepository,
    };

    pub(crate) const PROJECT_OPEN: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Open Blue Project",
        filters: BLUE_PROJECT_FILTERS,
        all_files: false,
        category: Category::Project,
    };

    pub(crate) const PROJECT_SAVE: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Save Blue Project",
        filters: BLUE_PROJECT_FILTERS,
        all_files: false,
        category: Category::Project,
    };

    pub(crate) const MIDI_IMPORT: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Select MIDI File",
        filters: MIDI_FILTERS,
        all_files: false,
        category: Category::Midi,
    };

    pub(crate) const IMPORT_CSD: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Select CSD File",
        filters: CSD_OPEN_FILTERS,
        all_files: false,
        category: Category::CsoundSource,
    };

    pub(crate) const IMPORT_ORC: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Select ORC File",
        filters: ORC_OPEN_FILTERS,
        all_files: false,
        category: Category::CsoundSource,
    };

    pub(crate) const IMPORT_SCO: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Select SCO File",
        filters: SCO_OPEN_FILTERS,
        all_files: false,
        category: Category::CsoundSource,
    };

    pub(crate) const SOUND_OBJECT_EXPORT: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export SoundObject XML",
        filters: SOUND_OBJECT_EXPORT_FILTERS,
        all_files: false,
        category: Category::SoundObject,
    };

    pub(crate) const UDO_IMPORT_BLUE: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Blue UDO (.blueUDO)",
        filters: BLUE_UDO_FILTERS,
        all_files: false,
        category: Category::Opcode,
    };

    pub(crate) const UDO_IMPORT_CSOUND: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Import Csound UDO (.udo, .inc, .orc, .csd)",
        filters: CSOUND_UDO_IMPORT_FILTERS,
        all_files: false,
        category: Category::Opcode,
    };

    pub(crate) const UDO_EXPORT_BLUE: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Blue UDO",
        filters: BLUE_UDO_FILTERS,
        all_files: false,
        category: Category::Opcode,
    };

    pub(crate) const UDO_EXPORT_CSOUND: Spec = Spec {
        kind: Kind::SaveFile,
        title: "Export Csound UDO",
        filters: CSOUND_UDO_EXPORT_FILTERS,
        all_files: false,
        category: Category::Opcode,
    };
}

// ── Session-scoped last-used folder memory (never persisted) ──────────────────

#[derive(Default)]
struct LastFolders(Mutex<HashMap<Category, PathBuf>>);

impl Global for LastFolders {}

fn get_last_folder(category: Category, cx: &mut App) -> Option<PathBuf> {
    let folders = cx.default_global::<LastFolders>();
    folders
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&category)
        .cloned()
}

fn record_last_folder(category: Category, kind: Kind, selected: &[PathBuf], cx: &mut App) {
    let Some(first) = selected.first() else {
        return;
    };
    let dir = match kind {
        Kind::OpenFolder => clean_existing_dir(first),
        Kind::OpenFile | Kind::OpenFiles | Kind::SaveFile => first
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .and_then(clean_existing_dir)
            .or_else(|| starting_dir_from_path(first)),
    };
    let Some(dir) = dir else {
        return;
    };
    cx.default_global::<LastFolders>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(category, dir);
}

// ── Starting folder normalization ─────────────────────────────────────────────

/// Strip Windows extended-length verbatim prefixes (`\\?\C:\...` and
/// `\\?\UNC\server\share\...`) because `rfd` ignores verbatim paths on Windows.
pub(crate) fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/')
        {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

fn clean_existing_dir(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() || !path.is_dir() {
        return None;
    }
    let canonical = std::fs::canonicalize(path).ok()?;
    Some(strip_windows_verbatim_prefix(&canonical))
}

fn starting_dir_from_path(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.is_dir() {
        return clean_existing_dir(path);
    }
    if path.is_file() {
        let parent = path.parent()?;
        let candidate = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        return clean_existing_dir(candidate);
    }
    None
}

/// Resolve a possibly-relative current file path against `project_folder`.
pub(crate) fn resolve_current_path(raw: &str, project_folder: Option<&Path>) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        Some(path)
    } else {
        project_folder.map(|dir| dir.join(path))
    }
}

/// For a relink/current file path whose file may have moved, keep the path if
/// it exists or fall back to its parent directory if that directory exists.
pub(crate) fn existing_or_parent_dir(path: PathBuf) -> PathBuf {
    if path.is_file() || path.is_dir() {
        path
    } else {
        path.parent()
            .filter(|parent| parent.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or(path)
    }
}

fn resolve_open_starting_folder(
    explicit: Option<&Path>,
    last_used: Option<&Path>,
    project_folder: Option<&Path>,
) -> Option<PathBuf> {
    explicit
        .and_then(starting_dir_from_path)
        .or_else(|| last_used.and_then(clean_existing_dir))
        .or_else(|| project_folder.and_then(clean_existing_dir))
}

fn resolve_save_starting_folder(explicit: Option<&Path>) -> Option<PathBuf> {
    explicit.and_then(clean_existing_dir)
}

fn resolve_starting_folder(request: &Request<'_>, cx: &mut App) -> Option<PathBuf> {
    match request.spec.kind {
        Kind::SaveFile => resolve_save_starting_folder(request.starting_folder.as_deref()),
        Kind::OpenFile | Kind::OpenFiles | Kind::OpenFolder => {
            let last_used = get_last_folder(request.spec.category, cx);
            resolve_open_starting_folder(
                request.starting_folder.as_deref(),
                last_used.as_deref(),
                request.project_folder.as_deref(),
            )
        }
    }
}

// ── Filter policy ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetOs {
    MacOs,
    #[cfg(any(not(target_os = "macos"), test))]
    Linux,
    Windows,
}

#[cfg(all(not(target_os = "macos"), not(test)))]
const CURRENT_TARGET: TargetOs = if cfg!(target_os = "windows") {
    TargetOs::Windows
} else {
    TargetOs::Linux
};

fn path_extension_lower(name: Option<&str>) -> Option<String> {
    let ext = Path::new(name?.trim()).extension()?.to_str()?;
    (!ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

fn filter_matches_extension(filter: &Filter, ext: &str) -> bool {
    filter
        .extensions
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(ext))
}

fn effective_filters(
    kind: Kind,
    filters: &[Filter],
    all_files: bool,
    suggested_name: Option<&str>,
    target: TargetOs,
) -> Vec<Filter> {
    if matches!(kind, Kind::OpenFolder) {
        return Vec::new();
    }
    if matches!(kind, Kind::OpenFile | Kind::OpenFiles) {
        // macOS open panels have no type dropdown and merge all filters into
        // one flat allowed-types list; passing any filter when All Files is
        // offered would block other files.
        if target == TargetOs::MacOs && all_files {
            return Vec::new();
        }
        // Empty filters already show every file on Windows/Linux and avoid
        // rfd calling SetDefaultExtension("*") on Windows.
        if filters.is_empty() && all_files {
            return Vec::new();
        }
        let mut out = filters.to_vec();
        if all_files {
            out.push(Filter {
                name: "All Files",
                extensions: &["*"],
            });
        }
        return out;
    }

    // Kind::SaveFile
    let suggested_ext = path_extension_lower(suggested_name);
    let matched_index = suggested_ext.as_deref().and_then(|ext| {
        filters
            .iter()
            .position(|f| filter_matches_extension(f, ext))
    });

    if target == TargetOs::Windows {
        // On Windows, rfd's win_cid passes filters[0].extensions[0] to
        // SetDefaultExtension and falls back to ("All Files", "*.*") when
        // no filters are registered. Never pass extensions: &["*"] at index 0.
        if filters.is_empty() || (matched_index.is_none() && all_files) {
            return Vec::new();
        }
        let mut out = filters.to_vec();
        if let Some(index) = matched_index {
            out.rotate_left(index);
        }
        if all_files {
            out.push(Filter {
                name: "All Files",
                extensions: &["*"],
            });
        }
        return out;
    }

    if filters.is_empty() && all_files {
        return Vec::new();
    }
    let mut out = filters.to_vec();
    if all_files {
        // On macOS, UTType(filenameExtension: "*") yields a literal `.*` UTI;
        // empty extensions map to setAllowedContentTypes(&[]), allowing any type.
        let extensions: &'static [&'static str] = if target == TargetOs::MacOs {
            &[]
        } else {
            &["*"]
        };
        out.push(Filter {
            name: "All Files",
            extensions,
        });
    }
    if let Some(index) = matched_index {
        out.rotate_left(index);
    } else if all_files {
        let last = out.len() - 1;
        out.rotate_left(last);
    }
    out
}

#[cfg(any(all(target_os = "macos", not(test)), test))]
fn collect_unique_extensions(filters: &[Filter]) -> Vec<&'static str> {
    let mut seen: Vec<&'static str> = Vec::new();
    for filter in filters {
        for ext in filter.extensions {
            if !ext.is_empty()
                && !seen
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(ext))
            {
                seen.push(ext);
            }
        }
    }
    seen
}

#[cfg(any(all(target_os = "macos", not(test)), test))]
fn ut_type_matches_filter_extensions(
    preferred_ext: Option<&str>,
    filter_extensions: &[&str],
) -> bool {
    let Some(ext) = preferred_ext else {
        return false;
    };
    filter_extensions
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(ext))
}

#[cfg(any(target_os = "linux", test))]
fn linux_case_insensitive_ext(ext: &str) -> String {
    if ext == "*" || ext.is_empty() {
        return "*".to_owned();
    }
    let mut out = String::with_capacity(ext.len() * 4);
    for ch in ext.chars() {
        if ch.is_ascii_alphabetic() {
            out.push('[');
            out.push(ch.to_ascii_lowercase());
            out.push(ch.to_ascii_uppercase());
            out.push(']');
        } else {
            out.push(ch);
        }
    }
    out
}

// ── Linux backend preflight ───────────────────────────────────────────────────

#[cfg(any(target_os = "linux", test))]
fn dbus_address_available(addr: &str, path_exists: &dyn Fn(&Path) -> bool) -> bool {
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return false;
    }
    for entry in trimmed.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if let Some(rest) = entry.strip_prefix("unix:path=") {
            let socket = rest.split(',').next().unwrap_or("");
            if !socket.is_empty() && path_exists(Path::new(socket)) {
                return true;
            }
        } else {
            return true;
        }
    }
    false
}

#[cfg(any(target_os = "linux", test))]
fn linux_dialog_backend_available(
    dbus_addr: Option<&std::ffi::OsStr>,
    runtime_dir: Option<&std::ffi::OsStr>,
    uid: Option<u32>,
    zenity_on_path: bool,
    path_exists: impl Fn(&Path) -> bool,
) -> bool {
    if dbus_addr
        .and_then(|v| v.to_str())
        .is_some_and(|addr| dbus_address_available(addr, &path_exists))
    {
        return true;
    }
    let runtime_bus = runtime_dir
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join("bus"))
        .or_else(|| uid.map(|uid| PathBuf::from(format!("/run/user/{uid}/bus"))));
    runtime_bus.is_some_and(|path| path_exists(&path)) || zenity_on_path
}

#[cfg(target_os = "linux")]
fn check_linux_dialog_backend() -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let dbus_addr = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
    let uid = std::fs::metadata("/proc/self")
        .ok()
        .map(|meta| meta.uid())
        .or_else(|| std::env::var("UID").ok().and_then(|s| s.parse().ok()));
    let zenity_on_path = std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            let candidate = dir.join("zenity");
            candidate
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
    });
    if !linux_dialog_backend_available(
        dbus_addr.as_deref(),
        runtime_dir.as_deref(),
        uid,
        zenity_on_path,
        Path::exists,
    ) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "No system file dialog service is available. Start an XDG desktop portal or install zenity.",
        )
        .into());
    }
    Ok(())
}

// ── Test recording seam ───────────────────────────────────────────────────────

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordedDialog {
    pub(crate) kind: Kind,
    pub(crate) title: &'static str,
    pub(crate) filters: &'static [Filter],
    pub(crate) all_files: bool,
    pub(crate) category: Category,
    pub(crate) starting_folder: Option<PathBuf>,
    pub(crate) suggested_name: Option<String>,
}

#[cfg(test)]
#[derive(Default)]
struct RecordedDialogs(Mutex<Vec<RecordedDialog>>);

#[cfg(test)]
impl Global for RecordedDialogs {}

#[cfg(test)]
fn record_request(request: &Request<'_>, starting_folder: &Option<PathBuf>, cx: &mut App) {
    cx.default_global::<RecordedDialogs>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(RecordedDialog {
            kind: request.spec.kind,
            title: request.spec.title,
            filters: request.spec.filters,
            all_files: request.spec.all_files,
            category: request.spec.category,
            starting_folder: starting_folder.clone(),
            suggested_name: request.suggested_name.map(str::to_owned),
        });
}

#[cfg(test)]
pub(crate) fn recorded_dialogs(cx: &mut App) -> Vec<RecordedDialog> {
    cx.default_global::<RecordedDialogs>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[cfg(test)]
pub(crate) fn last_folder(category: Category, cx: &mut App) -> Option<PathBuf> {
    get_last_folder(category, cx)
}

// ── macOS AppKit backend ──────────────────────────────────────────────────────

#[cfg(all(target_os = "macos", not(test)))]
mod macos_dialog {
    use super::*;
    use block2::RcBlock;
    use objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
        rc::Retained, runtime::NSObjectProtocol, sel,
    };
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSPopUpButton,
        NSSavePanel, NSTextField, NSView, NSWindow,
    };
    use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString, NSURL};
    use objc2_uniform_type_identifiers::UTType;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{
        cell::Cell,
        collections::HashSet,
        future::Future,
        pin::Pin,
        rc::Rc,
        sync::{Arc, Mutex},
        task::{Context, Poll, Waker},
    };

    struct OneshotState<T> {
        value: Option<T>,
        waker: Option<Waker>,
        closed: bool,
    }

    struct OneshotSender<T>(Arc<Mutex<OneshotState<T>>>);

    struct OneshotReceiver<T>(Arc<Mutex<OneshotState<T>>>);

    fn oneshot<T>() -> (OneshotSender<T>, OneshotReceiver<T>) {
        let state = Arc::new(Mutex::new(OneshotState {
            value: None,
            waker: None,
            closed: false,
        }));
        (OneshotSender(Arc::clone(&state)), OneshotReceiver(state))
    }

    impl<T> OneshotSender<T> {
        fn send(self, value: T) {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            state.value = Some(value);
            if let Some(waker) = state.waker.take() {
                drop(state);
                waker.wake();
            }
        }
    }

    impl<T> Drop for OneshotSender<T> {
        fn drop(&mut self) {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state.value.is_none() {
                state.closed = true;
                if let Some(waker) = state.waker.take() {
                    drop(state);
                    waker.wake();
                }
            }
        }
    }

    impl<T> Future for OneshotReceiver<T> {
        type Output = Option<T>;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(value) = state.value.take() {
                Poll::Ready(Some(value))
            } else if state.closed {
                Poll::Ready(None)
            } else {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    pub(super) fn parent_ns_window(window: &Window) -> Option<Retained<NSWindow>> {
        let raw = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = raw.as_raw() else {
            return None;
        };
        // SAFETY: Called synchronously inside `cx.update_window` on the main
        // thread while GPUI guarantees the AppKit `NSView` handle is live.
        let ns_view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        ns_view.window()
    }

    struct PanelCancelGuard {
        panel: Retained<NSSavePanel>,
        completed: Rc<Cell<bool>>,
        clear_accessory: bool,
        target: Option<Rc<Cell<Option<Retained<BlueSaveFormatTarget>>>>>,
    }

    impl Drop for PanelCancelGuard {
        fn drop(&mut self) {
            if !self.completed.get() {
                if self.clear_accessory {
                    self.panel.setAccessoryView(None);
                }
                if let Some(target) = &self.target {
                    let _ = target.take();
                }
                // SAFETY: Created and dropped on the main thread inside GPUI's
                // foreground task. Cancelling with `None` sender dismisses an
                // orphaned panel/sheet if the owning task or window drops early.
                unsafe { self.panel.cancel(None) };
            }
        }
    }

    fn resolve_ut_types(filters: &[Filter]) -> Vec<Retained<UTType>> {
        let mut seen = HashSet::new();
        let mut types = Vec::new();
        for ext in collect_unique_extensions(filters) {
            if let Some(ut_type) = UTType::typeWithFilenameExtension(&NSString::from_str(ext)) {
                let id = ut_type.identifier().to_string();
                if seen.insert(id) {
                    types.push(ut_type);
                }
            }
        }
        types
    }

    fn apply_save_filter(panel: &NSSavePanel, filter: &Filter) {
        if filter.extensions.is_empty() {
            panel.setAllowedContentTypes(&NSArray::new());
            panel.setAllowsOtherFileTypes(true);
            return;
        }
        let types = resolve_ut_types(std::slice::from_ref(filter));
        let primary_ext = types
            .first()
            .and_then(|ut| ut.preferredFilenameExtension())
            .map(|ext| ext.to_string());
        if types.is_empty()
            || !ut_type_matches_filter_extensions(primary_ext.as_deref(), filter.extensions)
        {
            // Fall back to unrestricted types when macOS has no matching UTType
            // or LaunchServices maps the extension to an unrelated preferred
            // extension (for example `.preset` -> `.anp`).
            panel.setAllowedContentTypes(&NSArray::new());
            panel.setAllowsOtherFileTypes(true);
        } else {
            panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
            panel.setAllowsOtherFileTypes(false);
        }
    }

    struct FormatMenuIvars {
        panel: Retained<NSSavePanel>,
        filters: Vec<Filter>,
    }

    define_class!(
        // SAFETY: `NSObject` has no subclassing requirements and
        // `BlueSaveFormatTarget` does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = FormatMenuIvars]
        struct BlueSaveFormatTarget;

        unsafe impl NSObjectProtocol for BlueSaveFormatTarget {}

        impl BlueSaveFormatTarget {
            #[unsafe(method(formatChanged:))]
            fn format_changed(&self, sender: &NSPopUpButton) {
                let index = sender.indexOfSelectedItem();
                if let Ok(index) = usize::try_from(index)
                    && let Some(filter) = self.ivars().filters.get(index)
                {
                    apply_save_filter(&self.ivars().panel, filter);
                }
            }
        }
    );

    impl BlueSaveFormatTarget {
        fn new(
            panel: Retained<NSSavePanel>,
            filters: Vec<Filter>,
            mtm: MainThreadMarker,
        ) -> Retained<Self> {
            let this = mtm
                .alloc::<Self>()
                .set_ivars(FormatMenuIvars { panel, filters });
            unsafe { msg_send![super(this), init] }
        }
    }

    fn build_format_accessory_view(
        panel: &Retained<NSSavePanel>,
        filters: &[Filter],
        mtm: MainThreadMarker,
    ) -> (Retained<NSView>, Retained<BlueSaveFormatTarget>) {
        let row_height = 36.0;
        let pad_x = 12.0;
        let gap = 8.0;

        let label = NSTextField::labelWithString(&NSString::from_str("Format:"), mtm);
        label.sizeToFit();
        let label_size = label.frame().size;
        let label_y = (row_height - label_size.height) * 0.5;
        label.setFrame(NSRect::new(NSPoint::new(pad_x, label_y), label_size));

        let popup = NSPopUpButton::initWithFrame_pullsDown(
            mtm.alloc(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 26.0)),
            false,
        );
        for filter in filters {
            popup.addItemWithTitle(&NSString::from_str(filter.name));
        }
        popup.selectItemAtIndex(0);
        popup.sizeToFit();
        let fitted = popup.frame().size;
        let popup_width = fitted.width.max(200.0);
        let popup_height = fitted.height;
        let popup_x = pad_x + label_size.width + gap;
        let popup_y = (row_height - popup_height) * 0.5;
        popup.setFrame(NSRect::new(
            NSPoint::new(popup_x, popup_y),
            NSSize::new(popup_width, popup_height),
        ));

        let target = BlueSaveFormatTarget::new(panel.clone(), filters.to_vec(), mtm);
        // SAFETY: `BlueSaveFormatTarget` responds to `formatChanged:` taking a
        // single `&NSPopUpButton` sender. `target` is kept alive until after
        // `panel.setAccessoryView(None)` in the completion handler or drop guard.
        unsafe {
            popup.setTarget(Some(target.as_ref()));
            popup.setAction(Some(sel!(formatChanged:)));
        }

        let total_width = popup_x + popup_width + pad_x;
        let container = NSView::initWithFrame(
            mtm.alloc(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(total_width, row_height)),
        );
        container.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxXMargin,
        );
        container.addSubview(&label);
        container.addSubview(&popup);
        (container, target)
    }

    pub(super) async fn open_paths(
        spec: Spec,
        starting_folder: Option<PathBuf>,
        parent: Option<Retained<NSWindow>>,
    ) -> Result<Option<Vec<PathBuf>>> {
        let Some(_mtm) = MainThreadMarker::new() else {
            return Err(std::io::Error::other(
                "macOS open dialog must be created on the main thread",
            )
            .into());
        };
        // AppKit can return nil despite objc2's nonnull annotation.
        // Never call `setLevel`: elevating to CGShieldingWindowLevel hangs Cmd+Shift+G.
        let panel: Option<Retained<NSOpenPanel>> =
            unsafe { msg_send![class!(NSOpenPanel), openPanel] };
        let Some(panel) = panel else {
            return Err(std::io::Error::other("macOS could not create the open dialog").into());
        };

        panel.setMessage(Some(&NSString::from_str(spec.title)));
        panel.setCanChooseFiles(matches!(spec.kind, Kind::OpenFile | Kind::OpenFiles));
        panel.setCanChooseDirectories(matches!(spec.kind, Kind::OpenFolder));
        panel.setAllowsMultipleSelection(matches!(spec.kind, Kind::OpenFiles));
        panel.setCanCreateDirectories(true);
        panel.setResolvesAliases(false);

        if let Some(dir) = starting_folder {
            panel.setDirectoryURL(NSURL::from_directory_path(&dir).as_deref());
        }

        let filters = effective_filters(
            spec.kind,
            spec.filters,
            spec.all_files,
            None,
            TargetOs::MacOs,
        );
        if !filters.is_empty() {
            let types = resolve_ut_types(&filters);
            if !types.is_empty() {
                panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
            }
        }

        let completed = Rc::new(Cell::new(false));
        let _cancel_guard = PanelCancelGuard {
            panel: Retained::into_super(panel.clone()),
            completed: Rc::clone(&completed),
            clear_accessory: false,
            target: None,
        };

        let (done_tx, done_rx) = oneshot();
        let done_tx = Cell::new(Some(done_tx));
        let handler = RcBlock::new({
            let panel = panel.clone();
            let completed = Rc::clone(&completed);
            move |response: NSModalResponse| {
                completed.set(true);
                let Some(done_tx) = done_tx.take() else {
                    return;
                };
                let result = (response == NSModalResponseOK)
                    .then(|| {
                        panel
                            .URLs()
                            .iter()
                            .filter(|url| url.isFileURL())
                            .filter_map(|url| url.to_file_path())
                            .collect::<Vec<_>>()
                    })
                    .filter(|paths| !paths.is_empty());
                done_tx.send(result);
            }
        });

        if let Some(parent) = parent.as_deref() {
            panel.beginSheetModalForWindow_completionHandler(parent, &handler);
        } else {
            panel.beginWithCompletionHandler(&handler);
        }
        Ok(done_rx.await.flatten())
    }

    pub(super) async fn save_path(
        spec: Spec,
        starting_folder: Option<PathBuf>,
        suggested_name: Option<String>,
        parent: Option<Retained<NSWindow>>,
    ) -> Result<Option<PathBuf>> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(std::io::Error::other(
                "macOS save dialog must be created on the main thread",
            )
            .into());
        };
        // AppKit can return nil despite objc2's nonnull annotation.
        // Never call `setLevel`: elevating to CGShieldingWindowLevel hangs Cmd+Shift+G.
        let panel: Option<Retained<NSSavePanel>> =
            unsafe { msg_send![class!(NSSavePanel), savePanel] };
        let Some(panel) = panel else {
            return Err(std::io::Error::other("macOS could not create the save dialog").into());
        };

        panel.setMessage(Some(&NSString::from_str(spec.title)));
        panel.setCanCreateDirectories(true);

        if let Some(dir) = starting_folder {
            panel.setDirectoryURL(NSURL::from_directory_path(&dir).as_deref());
        }

        let filters = effective_filters(
            Kind::SaveFile,
            spec.filters,
            spec.all_files,
            suggested_name.as_deref(),
            TargetOs::MacOs,
        );
        // Configure allowed content types before setting the suggested name so
        // AppKit does not rewrite the extension against stale defaults.
        if let Some(first) = filters.first() {
            apply_save_filter(&panel, first);
        }
        if let Some(name) = suggested_name.as_deref() {
            panel.setNameFieldStringValue(&NSString::from_str(name));
        }

        let target = if filters.len() > 1 {
            let (accessory, target) = build_format_accessory_view(&panel, &filters, mtm);
            panel.setAccessoryView(Some(&accessory));
            Some(target)
        } else {
            None
        };
        let target = Rc::new(Cell::new(target));

        let completed = Rc::new(Cell::new(false));
        let _cancel_guard = PanelCancelGuard {
            panel: panel.clone(),
            completed: Rc::clone(&completed),
            clear_accessory: true,
            target: Some(Rc::clone(&target)),
        };

        let (done_tx, done_rx) = oneshot();
        let done_tx = Cell::new(Some(done_tx));
        let handler = RcBlock::new({
            let panel = panel.clone();
            let completed = Rc::clone(&completed);
            let target = Rc::clone(&target);
            move |response: NSModalResponse| {
                completed.set(true);
                let Some(done_tx) = done_tx.take() else {
                    return;
                };
                // Clear the accessory view and drop the target before resolving
                // so no references remain between the panel and target.
                panel.setAccessoryView(None);
                let _ = target.take();
                let result = (response == NSModalResponseOK)
                    .then(|| {
                        panel
                            .URL()
                            .filter(|url| url.isFileURL())
                            .and_then(|url| url.to_file_path())
                    })
                    .flatten();
                done_tx.send(result);
            }
        });

        if let Some(parent) = parent.as_deref() {
            panel.beginSheetModalForWindow_completionHandler(parent, &handler);
        } else {
            panel.beginWithCompletionHandler(&handler);
        }
        Ok(done_rx.await.flatten())
    }
}

// ── Public dialog entry points ────────────────────────────────────────────────

#[cfg(all(not(target_os = "macos"), not(test)))]
fn build_rfd_dialog(
    spec: Spec,
    starting_folder: Option<PathBuf>,
    suggested_name: Option<&str>,
    window: &mut Window,
) -> rfd::AsyncFileDialog {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(window)
        .set_title(spec.title);
    if let Some(dir) = starting_folder {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = suggested_name {
        dialog = dialog.set_file_name(name);
    }
    for filter in effective_filters(
        spec.kind,
        spec.filters,
        spec.all_files,
        suggested_name,
        CURRENT_TARGET,
    ) {
        #[cfg(target_os = "linux")]
        {
            let exts: Vec<String> = filter
                .extensions
                .iter()
                .map(|ext| linux_case_insensitive_ext(ext))
                .collect();
            let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(filter.name, &refs);
        }
        #[cfg(not(target_os = "linux"))]
        {
            dialog = dialog.add_filter(filter.name, filter.extensions);
        }
    }
    dialog
}

pub(crate) fn open_paths(
    request: Request<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<Option<Vec<PathBuf>>>> {
    let kind = request.spec.kind;
    debug_assert!(matches!(
        kind,
        Kind::OpenFile | Kind::OpenFiles | Kind::OpenFolder
    ));
    let category = request.spec.category;
    let starting_folder = resolve_starting_folder(&request, cx);

    #[cfg(test)]
    {
        let _ = window;
        record_request(&request, &starting_folder, cx);
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: matches!(kind, Kind::OpenFile | Kind::OpenFiles),
            directories: matches!(kind, Kind::OpenFolder),
            multiple: matches!(kind, Kind::OpenFiles),
            prompt: Some(request.spec.title.into()),
        });
        cx.spawn(async move |cx| {
            let result = prompt.await?;
            if let Ok(Some(paths)) = &result {
                cx.update(|cx| record_last_folder(category, kind, paths, cx));
            }
            result
        })
    }

    #[cfg(all(target_os = "macos", not(test)))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        cx.spawn(async move |cx| {
            // Release GPUI's window borrow immediately before presenting the
            // AppKit sheet (avoiding gpui-kit#1352).
            let Ok(parent) = cx.update_window(window_handle, |_, window, _| {
                macos_dialog::parent_ns_window(window)
            }) else {
                return Ok(None);
            };
            let result = macos_dialog::open_paths(spec, starting_folder, parent).await?;
            if let Some(paths) = &result {
                cx.update(|cx| record_last_folder(category, kind, paths, cx));
            }
            Ok(result)
        })
    }

    #[cfg(all(not(target_os = "macos"), not(test)))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        let suggested_name = request.suggested_name.map(str::to_owned);
        cx.spawn(async move |cx| {
            #[cfg(target_os = "linux")]
            check_linux_dialog_backend()?;
            // Borrow and build immediately before starting the panel so GPUI's
            // window borrow is released (gpui-kit#1352) while the handle is
            // guaranteed live when rfd retains it.
            let Ok(dialog) = cx.update_window(window_handle, |_, window, _| {
                build_rfd_dialog(spec, starting_folder, suggested_name.as_deref(), window)
            }) else {
                return Ok(None);
            };
            let result = match kind {
                Kind::OpenFile => dialog
                    .pick_file()
                    .await
                    .map(|handle| vec![handle.path().to_path_buf()]),
                Kind::OpenFiles => dialog.pick_files().await.map(|handles| {
                    handles
                        .into_iter()
                        .map(|h| h.path().to_path_buf())
                        .collect()
                }),
                Kind::OpenFolder => dialog
                    .pick_folder()
                    .await
                    .map(|handle| vec![handle.path().to_path_buf()]),
                Kind::SaveFile => unreachable!(),
            };
            if let Some(paths) = &result {
                cx.update(|cx| record_last_folder(category, kind, paths, cx));
            }
            Ok(result)
        })
    }
}

pub(crate) fn save_path(
    request: Request<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<Option<PathBuf>>> {
    debug_assert!(matches!(request.spec.kind, Kind::SaveFile));
    let category = request.spec.category;
    let starting_folder = resolve_starting_folder(&request, cx);

    #[cfg(test)]
    {
        let _ = window;
        record_request(&request, &starting_folder, cx);
        let directory = starting_folder.unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&directory, request.suggested_name);
        cx.spawn(async move |cx| {
            let result = prompt.await?;
            if let Ok(Some(path)) = &result {
                cx.update(|cx| {
                    record_last_folder(category, Kind::SaveFile, std::slice::from_ref(path), cx)
                });
            }
            result
        })
    }

    #[cfg(all(target_os = "macos", not(test)))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        let suggested_name = request.suggested_name.map(str::to_owned);
        cx.spawn(async move |cx| {
            // Release GPUI's window borrow immediately before presenting the
            // AppKit sheet (avoiding gpui-kit#1352).
            let Ok(parent) = cx.update_window(window_handle, |_, window, _| {
                macos_dialog::parent_ns_window(window)
            }) else {
                return Ok(None);
            };
            let result =
                macos_dialog::save_path(spec, starting_folder, suggested_name, parent).await?;
            if let Some(path) = &result {
                cx.update(|cx| {
                    record_last_folder(category, Kind::SaveFile, std::slice::from_ref(path), cx)
                });
            }
            Ok(result)
        })
    }

    #[cfg(all(not(target_os = "macos"), not(test)))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        let suggested_name = request.suggested_name.map(str::to_owned);
        cx.spawn(async move |cx| {
            #[cfg(target_os = "linux")]
            check_linux_dialog_backend()?;
            let Ok(dialog) = cx.update_window(window_handle, |_, window, _| {
                build_rfd_dialog(spec, starting_folder, suggested_name.as_deref(), window)
            }) else {
                return Ok(None);
            };
            let result = dialog
                .save_file()
                .await
                .map(|handle| handle.path().to_path_buf());
            if let Some(path) = &result {
                cx.update(|cx| {
                    record_last_folder(category, Kind::SaveFile, std::slice::from_ref(path), cx)
                });
            }
            Ok(result)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn strip_windows_verbatim_prefix_handles_drive_and_unc_and_passthrough() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\me\music")),
            PathBuf::from(r"C:\Users\me\music")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\c:/Users/me")),
            PathBuf::from(r"c:/Users/me")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\dir")),
            PathBuf::from(r"\\server\share\dir")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new("/Users/me/music")),
            PathBuf::from("/Users/me/music")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\Volume{abc}\foo")),
            PathBuf::from(r"\\?\Volume{abc}\foo")
        );
    }

    #[test]
    fn starting_folder_resolution_canonicalizes_and_omits_missing() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        let file = nested.join("piece.blue");
        std::fs::write(&file, "").unwrap();
        let canonical_nested = std::fs::canonicalize(&nested).unwrap();
        let missing = dir.path().join("does-not-exist");

        assert_eq!(
            resolve_open_starting_folder(Some(&missing), None, None),
            None
        );
        assert_eq!(
            resolve_open_starting_folder(Some(&file), None, None),
            Some(canonical_nested.clone())
        );
        assert_eq!(
            resolve_open_starting_folder(Some(&nested), None, None),
            Some(canonical_nested.clone())
        );

        let relative = nested.join("..").join("nested");
        assert_eq!(
            resolve_open_starting_folder(Some(&relative), None, None),
            Some(canonical_nested.clone())
        );

        #[cfg(unix)]
        {
            let link = dir.path().join("link-to-nested");
            std::os::unix::fs::symlink(&nested, &link).unwrap();
            assert_eq!(
                resolve_open_starting_folder(Some(&link), None, None),
                Some(canonical_nested.clone())
            );
        }

        let project = dir.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let last = dir.path().join("last");
        std::fs::create_dir(&last).unwrap();
        let canonical_project = std::fs::canonicalize(&project).unwrap();
        let canonical_last = std::fs::canonicalize(&last).unwrap();

        // Priority: explicit > last_used > project_folder > None
        assert_eq!(
            resolve_open_starting_folder(Some(&file), Some(&last), Some(&project)),
            Some(canonical_nested)
        );
        assert_eq!(
            resolve_open_starting_folder(Some(&missing), Some(&last), Some(&project)),
            Some(canonical_last)
        );
        assert_eq!(
            resolve_open_starting_folder(None, Some(&missing), Some(&project)),
            Some(canonical_project.clone())
        );
        assert_eq!(
            resolve_open_starting_folder(None, None, Some(&missing)),
            None
        );

        // Save dialogs only use explicit existing directory (never last/project).
        assert_eq!(resolve_save_starting_folder(Some(&missing)), None);
        assert_eq!(resolve_save_starting_folder(Some(&file)), None);
        assert_eq!(
            resolve_save_starting_folder(Some(&project)),
            Some(canonical_project)
        );
    }

    #[test]
    fn filter_policy_handles_macos_windows_linux_and_save_rotation() {
        // Open dialogs
        assert!(
            effective_filters(Kind::OpenFile, JAR_FILTERS, true, None, TargetOs::MacOs).is_empty()
        );
        assert!(
            effective_filters(Kind::OpenFiles, SYSEX_FILTERS, true, None, TargetOs::MacOs)
                .is_empty()
        );
        assert!(
            effective_filters(Kind::OpenFolder, JAR_FILTERS, false, None, TargetOs::Linux)
                .is_empty()
        );
        // Empty filters + all_files omits wildcard filter on Windows and Linux.
        assert!(effective_filters(Kind::OpenFile, &[], true, None, TargetOs::Windows).is_empty());
        assert!(effective_filters(Kind::OpenFile, &[], true, None, TargetOs::Linux).is_empty());

        let strict = effective_filters(
            Kind::OpenFile,
            BLUE_PROJECT_FILTERS,
            false,
            None,
            TargetOs::MacOs,
        );
        assert_eq!(strict, BLUE_PROJECT_FILTERS);

        let non_macos_all = effective_filters(
            Kind::OpenFile,
            SOUNDFONT_FILTERS,
            true,
            None,
            TargetOs::Linux,
        );
        assert_eq!(non_macos_all.len(), 2);
        assert_eq!(non_macos_all[0].name, "SoundFont Files");
        assert_eq!(non_macos_all[1].name, "All Files");
        assert_eq!(non_macos_all[1].extensions, &["*"]);

        // macOS save with all_files uses empty extensions (not "*").
        let macos_save_flac = effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some("piece.flac"),
            TargetOs::MacOs,
        );
        assert_eq!(macos_save_flac[0].name, "FLAC");
        let macos_all = macos_save_flac
            .iter()
            .find(|f| f.name == "All Files")
            .unwrap();
        assert!(macos_all.extensions.is_empty());

        // .aiff and .aifc rotate AIFF to index 0.
        for name in ["out.aiff", "out.AIFC"] {
            let filters = effective_filters(
                Kind::SaveFile,
                RENDER_DISK_FILTERS,
                true,
                Some(name),
                TargetOs::Linux,
            );
            assert_eq!(filters[0].name, "AIFF", "{name}");
        }

        // Unknown extension with all_files:
        // - macOS puts ("All Files", &[]) at index 0.
        let macos_unknown = effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some("out.custom"),
            TargetOs::MacOs,
        );
        assert_eq!(macos_unknown[0].name, "All Files");
        assert!(macos_unknown[0].extensions.is_empty());
        // - Linux puts ("All Files", &["*"]) at index 0.
        let linux_unknown = effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some("out.custom"),
            TargetOs::Linux,
        );
        assert_eq!(linux_unknown[0].name, "All Files");
        assert_eq!(linux_unknown[0].extensions, &["*"]);
        // - Windows omits filters entirely so win_cid uses ("All Files", "*.*")
        //   without SetDefaultExtension("*").
        assert!(
            effective_filters(
                Kind::SaveFile,
                RENDER_DISK_FILTERS,
                true,
                Some("out.custom"),
                TargetOs::Windows,
            )
            .is_empty()
        );
        // - Windows with matched extension keeps that filter at index 0.
        let win_flac = effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some("out.flac"),
            TargetOs::Windows,
        );
        assert_eq!(win_flac[0].name, "FLAC");
        assert_eq!(win_flac.last().unwrap().name, "All Files");
    }

    #[test]
    fn linux_extension_glob_is_case_insensitive() {
        assert_eq!(linux_case_insensitive_ext("wav"), "[wW][aA][vV]");
        assert_eq!(
            linux_case_insensitive_ext("blueUDO"),
            "[bB][lL][uU][eE][uU][dD][oO]"
        );
        assert_eq!(linux_case_insensitive_ext("sf2"), "[sS][fF]2");
        assert_eq!(linux_case_insensitive_ext("*"), "*");
        assert_eq!(linux_case_insensitive_ext(""), "*");
    }

    #[test]
    fn linux_backend_preflight_requires_live_socket_or_zenity() {
        let missing = |_: &Path| false;
        // Neither dbus, runtime bus, nor zenity.
        assert!(!linux_dialog_backend_available(
            None, None, None, false, missing
        ));
        assert!(!linux_dialog_backend_available(
            Some(OsStr::new("")),
            Some(OsStr::new("")),
            Some(1000),
            false,
            missing
        ));
        // Missing unix:path socket is rejected; existing socket (with options) is accepted.
        assert!(!linux_dialog_backend_available(
            Some(OsStr::new("unix:path=/run/user/1000/missing,guid=abc")),
            None,
            None,
            false,
            missing
        ));
        assert!(linux_dialog_backend_available(
            Some(OsStr::new("unix:path=/run/user/1000/bus,guid=abc")),
            None,
            None,
            false,
            |p| p == Path::new("/run/user/1000/bus")
        ));
        // Empty XDG_RUNTIME_DIR falls back to /run/user/<uid>/bus.
        assert!(linux_dialog_backend_available(
            None,
            Some(OsStr::new("")),
            Some(1000),
            false,
            |p| p == Path::new("/run/user/1000/bus")
        ));
        // Non-empty XDG_RUNTIME_DIR checks <dir>/bus.
        assert!(linux_dialog_backend_available(
            None,
            Some(OsStr::new("/tmp/xdg-rt")),
            Some(1000),
            false,
            |p| p == Path::new("/tmp/xdg-rt/bus")
        ));
        // zenity on PATH is sufficient alone.
        assert!(linux_dialog_backend_available(
            None, None, None, true, missing
        ));
    }

    #[test]
    fn all_dialog_specs_have_titles_valid_filters_and_categories() {
        let all: &[(&str, Spec)] = &[
            ("settings/scripts.rs:14", specs::JAVA_HELPER),
            ("score_panel/sound_object.rs:446", specs::AUDIO_FILE_OBJECT),
            ("score_panel/scale.rs:61", specs::SCALE),
            ("offline.rs:582 (wave)", specs::RENDER_TO_DISK),
            ("offline.rs:582 (wave_and_play)", specs::RENDER_AND_PLAY),
            ("offline.rs:582 (wave_and_open)", specs::RENDER_AND_OPEN),
            ("offline.rs:582 (csd)", specs::EXPORT_CSD),
            ("midi/scale.rs:29", specs::SCALE),
            ("control_actions.rs:520", specs::MCP_RENDER_FOLDER),
            (
                "libraries/exchange.rs:390 (instrument)",
                specs::LIBRARY_EXPORT_INSTRUMENT,
            ),
            ("libraries/exchange.rs:390 (udo)", specs::LIBRARY_EXPORT_UDO),
            (
                "libraries/exchange.rs:390 (sound_object)",
                specs::LIBRARY_EXPORT_SOUND_OBJECT,
            ),
            (
                "libraries/exchange.rs:390 (effect)",
                specs::LIBRARY_EXPORT_EFFECT,
            ),
            ("libraries/exchange.rs:396 (import)", specs::LIBRARY_IMPORT),
            (
                "libraries/exchange.rs:396 (directory)",
                specs::LIBRARY_IMPORT_DIR,
            ),
            (
                "libraries/exchange.rs:396 (export_all)",
                specs::LIBRARY_EXPORT_ALL,
            ),
            (
                "libraries/exchange.rs:396 (restore)",
                specs::LIBRARY_RESTORE,
            ),
            ("tracker/columns/configuration.rs:235", specs::SCALE),
            ("orchestra/blue_x7/sysex.rs:81", specs::SYSEX_IMPORT),
            ("orchestra/menu/files.rs:300", specs::INSTRUMENT_IMPORT),
            ("orchestra/menu/files.rs:307", specs::INSTRUMENT_EXPORT),
            ("bsb/field.rs:705", specs::BSB_FILE),
            ("bsb/presets/files.rs:123", specs::PRESET_IMPORT),
            ("bsb/presets/files.rs:174", specs::PRESET_EXPORT),
            ("soundfont_viewer.rs:165", specs::SOUNDFONT),
            (
                "code_repository/exchange.rs:300",
                specs::CODE_REPOSITORY_IMPORT,
            ),
            (
                "code_repository/exchange.rs:397",
                specs::CODE_REPOSITORY_EXPORT,
            ),
            ("files.rs:98", specs::PROJECT_OPEN),
            ("files.rs:451", specs::PROJECT_SAVE),
            ("midi_import.rs:21", specs::MIDI_IMPORT),
            ("missing_audio.rs:366", specs::MISSING_AUDIO_REPLACE),
            ("files/sources.rs:164 (csd)", specs::IMPORT_CSD),
            ("files/sources.rs:164 (orc)", specs::IMPORT_ORC),
            ("files/sources.rs:164 (sco)", specs::IMPORT_SCO),
            ("audio_player.rs:175", specs::AUDIO_PLAYER),
            ("timeline/audio.rs:186 (add)", specs::TRACK_AUDIO_ADD),
            ("timeline/audio.rs:186 (relink)", specs::TRACK_AUDIO_RELINK),
            (
                "timeline/structure/transforms.rs:195",
                specs::SOUND_OBJECT_EXPORT,
            ),
            ("opcodes/files.rs:216 (blue)", specs::UDO_IMPORT_BLUE),
            ("opcodes/files.rs:216 (csound)", specs::UDO_IMPORT_CSOUND),
            ("opcodes/files.rs:255 (blue)", specs::UDO_EXPORT_BLUE),
            ("opcodes/files.rs:255 (csound)", specs::UDO_EXPORT_CSOUND),
        ];

        for (label, spec) in all {
            assert!(!spec.title.trim().is_empty(), "{label} has empty title");
            match spec.kind {
                Kind::OpenFolder => {
                    assert!(spec.filters.is_empty(), "{label} folder dialog has filters");
                    assert!(!spec.all_files, "{label} folder dialog sets all_files");
                }
                Kind::OpenFile | Kind::OpenFiles | Kind::SaveFile => {
                    assert!(
                        !spec.filters.is_empty() || spec.all_files,
                        "{label} has neither filters nor all_files"
                    );
                    for filter in spec.filters {
                        assert!(!filter.name.is_empty(), "{label} filter has empty name");
                        assert!(
                            !filter.extensions.is_empty(),
                            "{label} filter {} has no extensions",
                            filter.name
                        );
                        for ext in filter.extensions {
                            assert!(
                                !ext.starts_with('.'),
                                "{label} filter ext {ext:?} must not start with dot"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_other_production_file_calls_gpui_prompts_rfd_or_appkit_panels() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut violations = Vec::new();
        scan_production_sources(&root, &mut violations);
        assert!(
            violations.is_empty(),
            "Direct prompt, rfd, or AppKit panel usage outside file_dialog.rs:\n{}",
            violations.join("\n")
        );
    }

    #[test]
    fn source_guard_catches_violations_after_early_cfg_test_items() {
        let sample = r#"
#[cfg(test)]
mod tests;

#[cfg(test)]
mod inline {
    fn helper() {
        let _braces = "} not closing";
        cx.prompt_for_paths(todo!());
    }
}

fn prod_after_tests() {
    use rfd::AsyncFileDialog;
    let _ = rfd :: AsyncFileDialog::new();
    extern crate rfd;
    let _ = cx.prompt_for_new_path(todo!(), None);
    use objc2_app_kit::NSOpenPanel;
    let _ = class!(NSSavePanel);
}
"#;
        let hits = find_dialog_violations(sample);
        let lines: Vec<usize> = hits.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, vec![14, 15, 16, 17, 18, 19], "{hits:?}");
    }

    #[test]
    fn ut_type_matches_filter_extensions_rejects_hijacked_and_missing_types() {
        assert!(!ut_type_matches_filter_extensions(Some("anp"), &["preset"]));
        assert!(ut_type_matches_filter_extensions(
            Some("blueudo"),
            &["blueUDO"]
        ));
        assert!(ut_type_matches_filter_extensions(
            Some("aiff"),
            &["aif", "aiff", "aifc"]
        ));
        assert!(!ut_type_matches_filter_extensions(None, &["blue"]));
    }

    #[test]
    fn collect_unique_extensions_deduplicates_case_insensitively() {
        let filters = &[
            Filter {
                name: "Audio A",
                extensions: &["wav", "aif", "WAV"],
            },
            Filter {
                name: "Audio B",
                extensions: &["", "Aif", "flac"],
            },
        ];
        assert_eq!(
            collect_unique_extensions(filters),
            vec!["wav", "aif", "flac"]
        );
    }

    #[test]
    fn resolve_current_and_existing_or_parent_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let existing_dir = dir.path().join("media");
        std::fs::create_dir(&existing_dir).unwrap();
        let existing_file = existing_dir.join("clip.wav");
        std::fs::write(&existing_file, "").unwrap();
        let missing_in_existing = existing_dir.join("moved.wav");
        let missing_in_missing = dir.path().join("nope").join("moved.wav");

        assert_eq!(resolve_current_path("   ", Some(&existing_dir)), None);
        assert_eq!(
            resolve_current_path("clip.wav", Some(&existing_dir)),
            Some(existing_file.clone())
        );
        assert_eq!(
            resolve_current_path(existing_file.to_str().unwrap(), None),
            Some(existing_file.clone())
        );
        assert_eq!(resolve_current_path("clip.wav", None), None);

        assert_eq!(existing_or_parent_dir(existing_file.clone()), existing_file);
        assert_eq!(existing_or_parent_dir(missing_in_existing), existing_dir);
        assert_eq!(
            existing_or_parent_dir(missing_in_missing.clone()),
            missing_in_missing
        );
    }

    fn strip_cfg_test_items(source: &str) -> Vec<(usize, String)> {
        let bytes = source.as_bytes();
        let mut out: Vec<(usize, String)> = Vec::new();
        let mut i = 0;
        let mut line = 1;
        let mut current = String::new();
        let mut in_test_item = false;
        let mut awaiting_body = false;
        let mut brace_depth: usize = 0;

        while i < bytes.len() {
            // Skip line comments
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                let start = i;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                if !in_test_item {
                    current.push_str(&source[start..i]);
                }
                continue;
            }
            // Skip block comments
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                let start = i;
                i += 2;
                let mut depth = 1usize;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        if bytes[i] == b'\n' {
                            if !in_test_item {
                                out.push((line, std::mem::take(&mut current)));
                            }
                            line += 1;
                        }
                        i += 1;
                    }
                }
                let _ = start;
                continue;
            }
            // Skip normal/raw string literals
            if bytes[i] == b'"'
                || (bytes[i] == b'r'
                    && i + 1 < bytes.len()
                    && (bytes[i + 1] == b'"' || bytes[i + 1] == b'#'))
            {
                let start = i;
                if bytes[i] == b'r' {
                    let mut hashes = 0;
                    let mut j = i + 1;
                    while j < bytes.len() && bytes[j] == b'#' {
                        hashes += 1;
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'"' {
                        j += 1;
                        while j < bytes.len() {
                            if bytes[j] == b'\n' {
                                if !in_test_item {
                                    out.push((line, std::mem::take(&mut current)));
                                }
                                line += 1;
                                j += 1;
                                continue;
                            }
                            if bytes[j] == b'"'
                                && j + 1 + hashes <= bytes.len()
                                && bytes[j + 1..j + 1 + hashes].iter().all(|&b| b == b'#')
                            {
                                j += 1 + hashes;
                                break;
                            }
                            j += 1;
                        }
                        if !in_test_item {
                            current.push_str(&source[start..j]);
                        }
                        i = j;
                        continue;
                    }
                } else {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                            continue;
                        }
                        if bytes[i] == b'\n' {
                            if !in_test_item {
                                out.push((line, std::mem::take(&mut current)));
                            }
                            line += 1;
                            i += 1;
                            continue;
                        }
                        if bytes[i] == b'"' {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    if !in_test_item {
                        current.push_str(&source[start..i]);
                    }
                    continue;
                }
            }
            // Detect #[cfg(test)] attribute at top level
            if !in_test_item && bytes[i] == b'#' && source[i..].starts_with("#[cfg(test)]") {
                in_test_item = true;
                awaiting_body = true;
                brace_depth = 0;
                i += "#[cfg(test)]".len();
                continue;
            }
            let ch = source[i..].chars().next().unwrap();
            if ch == '\n' {
                if !in_test_item {
                    out.push((line, std::mem::take(&mut current)));
                }
                line += 1;
                i += 1;
                continue;
            }
            if in_test_item {
                if ch == '{' {
                    awaiting_body = false;
                    brace_depth += 1;
                } else if ch == '}' && brace_depth > 0 {
                    brace_depth -= 1;
                    if brace_depth == 0 {
                        in_test_item = false;
                    }
                } else if ch == ';' && awaiting_body {
                    awaiting_body = false;
                    in_test_item = false;
                }
            } else {
                current.push(ch);
            }
            i += ch.len_utf8();
        }
        if !in_test_item && !current.is_empty() {
            out.push((line, current));
        }
        out
    }

    fn contains_rfd_reference(line: &str) -> bool {
        if line.contains("rfd::") {
            return true;
        }
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("rfd::") {
            return true;
        }
        let tokens: Vec<&str> = line
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|t| !t.is_empty())
            .collect();
        tokens.windows(2).any(|w| w == ["use", "rfd"])
            || tokens.windows(3).any(|w| w == ["extern", "crate", "rfd"])
    }

    fn contains_appkit_panel_reference(line: &str) -> bool {
        line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|token| token == "NSOpenPanel" || token == "NSSavePanel")
    }

    fn find_dialog_violations(source: &str) -> Vec<(usize, String)> {
        let mut hits = Vec::new();
        for (line_no, text) in strip_cfg_test_items(source) {
            if text.contains("prompt_for_paths")
                || text.contains("prompt_for_new_path")
                || contains_rfd_reference(&text)
                || contains_appkit_panel_reference(&text)
            {
                hits.push((line_no, text.trim().to_owned()));
            }
        }
        hits
    }

    fn scan_production_sources(dir: &Path, violations: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
                if name == "tests" || name.ends_with("_test") {
                    continue;
                }
                scan_production_sources(&path, violations);
                continue;
            }
            if path.extension().and_then(OsStr::to_str) != Some("rs") {
                continue;
            }
            let file_name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
            if file_name == "file_dialog.rs"
                || file_name == "tests.rs"
                || file_name.ends_with("_test.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (index, line) in find_dialog_violations(&text) {
                violations.push(format!("{}:{}: {}", path.display(), index, line));
            }
        }
    }

    #[gpui_kit::test]
    fn session_last_folder_is_isolated_per_category(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let audio_dir = dir.path().join("audio");
        let scale_dir = dir.path().join("scales");
        std::fs::create_dir(&audio_dir).unwrap();
        std::fs::create_dir(&scale_dir).unwrap();
        let audio_file = audio_dir.join("tone.wav");
        std::fs::write(&audio_file, "").unwrap();
        let canonical_audio = std::fs::canonicalize(&audio_dir).unwrap();

        cx.update(|cx| {
            record_last_folder(Category::Audio, Kind::OpenFile, &[audio_file], cx);
            assert_eq!(last_folder(Category::Audio, cx), Some(canonical_audio));
            assert_eq!(last_folder(Category::Scale, cx), None);
        });
    }

    #[gpui_kit::test]
    fn test_seam_records_requests_and_updates_session_folder_on_confirm(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use std::{cell::RefCell, rc::Rc};

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects");
        std::fs::create_dir(&folder).unwrap();
        let chosen = folder.join("study.blue");
        std::fs::write(&chosen, "").unwrap();
        let canonical = std::fs::canonicalize(&folder).unwrap();

        let (_, cx) = cx.add_window_view(|_, _| gpui_kit::Empty);
        let open_result = Rc::new(RefCell::new(None));
        let open_slot = open_result.clone();
        let folder_for_open = folder.clone();
        cx.update(|window, cx| {
            let task = open_paths(
                specs::PROJECT_OPEN
                    .request()
                    .project_folder(Some(folder_for_open)),
                window,
                cx,
            );
            cx.spawn(async move |_| {
                *open_slot.borrow_mut() = Some(task.await);
            })
            .detach();
            let recorded = recorded_dialogs(cx);
            assert_eq!(recorded.len(), 1);
            assert_eq!(recorded[0].kind, Kind::OpenFile);
            assert_eq!(recorded[0].title, "Open Blue Project");
            assert_eq!(recorded[0].category, Category::Project);
            assert_eq!(recorded[0].filters, BLUE_PROJECT_FILTERS);
            assert!(!recorded[0].all_files);
            assert_eq!(recorded[0].starting_folder, Some(canonical.clone()));
        });
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
        cx.run_until_parked();
        assert_eq!(
            open_result
                .borrow()
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .as_ref()
                .map(Vec::len),
            Some(1)
        );
        cx.update(|_, cx| {
            assert_eq!(last_folder(Category::Project, cx), Some(canonical.clone()));
        });

        let save_result = Rc::new(RefCell::new(None));
        let save_slot = save_result.clone();
        cx.update(|window, cx| {
            let task = save_path(
                specs::EXPORT_CSD
                    .request()
                    .starting_folder(Some(folder))
                    .suggested_name(Some("piece.csd")),
                window,
                cx,
            );
            cx.spawn(async move |_| {
                *save_slot.borrow_mut() = Some(task.await);
            })
            .detach();
            let recorded = recorded_dialogs(cx);
            assert_eq!(recorded.len(), 2);
            assert_eq!(recorded[1].kind, Kind::SaveFile);
            assert_eq!(recorded[1].title, "Generate CSD to File");
            assert_eq!(recorded[1].suggested_name.as_deref(), Some("piece.csd"));
            assert_eq!(recorded[1].starting_folder, Some(canonical));
        });
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| None);
        cx.run_until_parked();
        assert_eq!(
            save_result.borrow().as_ref().unwrap().as_ref().unwrap(),
            &None
        );
    }
}
