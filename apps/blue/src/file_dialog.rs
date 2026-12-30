//! Single entry point for native open/save dialogs via `rfd`.
//!
//! No other production file in `apps/blue/src/` calls GPUI's path prompts
//! or mentions `rfd`. In `#[cfg(test)]`, requests delegate to GPUI's simulated
//! prompts and are recorded for descriptor assertions.

use blue_host::conventional_path;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Entity, Global, Task, WeakEntity, Window};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[cfg(not(test))]
use gpui_kit::Result;
#[cfg(test)]
use gpui_kit::{PathPromptOptions, Result};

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
    Example,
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

pub(crate) const PROJECT_OPEN_EXTENSIONS: &[&str] = &["blue", "blue~"];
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

    pub(crate) const PROJECT_AUDIO_FOLDER: Spec = Spec {
        kind: Kind::OpenFolder,
        title: "Choose Project Audio Folder",
        filters: &[],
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
        kind: Kind::OpenFiles,
        title: "Open Blue Project",
        filters: &[Filter {
            name: "Blue Project or Recovery Copy",
            extensions: PROJECT_OPEN_EXTENSIONS,
        }],
        all_files: false,
        category: Category::Project,
    };

    pub(crate) const EXAMPLE_OPEN: Spec = Spec {
        kind: Kind::OpenFile,
        title: "Open Example Project",
        filters: BLUE_PROJECT_FILTERS,
        all_files: false,
        category: Category::Example,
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

fn clean_existing_dir(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() || !path.is_dir() {
        return None;
    }
    let canonical = std::fs::canonicalize(path).ok()?;
    Some(conventional_path(&canonical))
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

/// Snapshot only the dialog hints here. A remembered directory may be on
/// an offline volume, so the native picker resolves its path on a worker.
fn starting_folder_resolver(
    request: &Request<'_>,
    cx: &mut App,
) -> impl FnOnce() -> Option<PathBuf> + Send + 'static {
    let spec = request.spec;
    let explicit = request.starting_folder.clone();
    let project = request.project_folder.clone();
    let last = get_last_folder(spec.category, cx);
    let preferred = (spec.category == Category::Project)
        .then(|| PathBuf::from(crate::settings::current(cx).work_directory));
    move || {
        if spec == specs::PROJECT_AUDIO_FOLDER {
            return explicit;
        }
        let saving = spec.kind == Kind::SaveFile;
        let specific = if saving {
            resolve_save_starting_folder(explicit.as_deref())
        } else {
            resolve_open_starting_folder(explicit.as_deref(), last.as_deref(), project.as_deref())
        };
        let Some(preferred) = preferred else {
            return specific;
        };
        specific
            .or_else(|| {
                if saving {
                    last.as_deref().and_then(clean_existing_dir)
                } else {
                    None
                }
            })
            .or_else(|| {
                if preferred.is_absolute() {
                    clean_existing_dir(&preferred)
                } else {
                    None
                }
            })
            .or_else(|| {
                if saving {
                    std::env::home_dir().as_deref().and_then(clean_existing_dir)
                } else {
                    None
                }
            })
    }
}

#[cfg(test)]
fn resolve_starting_folder(request: &Request<'_>, cx: &mut App) -> Option<PathBuf> {
    starting_folder_resolver(request, cx)()
}

// ── Filter policy ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetOs {
    MacOs,
    Linux,
    Windows,
}

#[cfg(not(test))]
const CURRENT_TARGET: TargetOs = if cfg!(target_os = "macos") {
    TargetOs::MacOs
} else if cfg!(target_os = "windows") {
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

#[cfg(all(target_os = "linux", not(test)))]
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

// ── Public dialog entry points ────────────────────────────────────────────────

#[cfg(not(test))]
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

// Native pickers and sheets can deactivate their parent without occupying
// GPUI's prompt slot. Scope the lifetime to the originating frame. Sharing a
// token covers overlapping requests and dropping a cancelled task releases it.
#[derive(Default)]
struct NativeDialogs(HashMap<AnyWindowHandle, WeakEntity<()>>);
impl Global for NativeDialogs {}

pub(crate) fn active_dialog(window: &Window, cx: &App) -> Option<Entity<()>> {
    cx.try_global::<NativeDialogs>()?
        .0
        .get(&window.window_handle())?
        .upgrade()
}

fn dialog_token(window: &Window, cx: &mut App) -> Entity<()> {
    if let Some(token) = active_dialog(window, cx) {
        return token;
    }
    let token = cx.new(|_| ());
    let dialogs = cx.default_global::<NativeDialogs>();
    dialogs.0.retain(|_, dialog| dialog.upgrade().is_some());
    dialogs.0.insert(window.window_handle(), token.downgrade());
    token
}

/// Keep a panel's preview alive while its native question owns focus.
pub(crate) fn panel_question<F: Future + 'static>(
    answer: F,
    window: &Window,
    cx: &mut App,
) -> Task<F::Output> {
    let token = dialog_token(window, cx);
    cx.spawn(async move |_| {
        let _dialog = token;
        answer.await
    })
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
    // Project audio access is a session grant. Its owner validates the reply
    // on a worker. Never probe or remember an unaccepted path here.
    let remember = request.spec != specs::PROJECT_AUDIO_FOLDER;
    let resolve = starting_folder_resolver(&request, cx);
    let token = dialog_token(window, cx);

    #[cfg(test)]
    {
        let starting_folder = resolve();
        record_request(&request, &starting_folder, cx);
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: matches!(kind, Kind::OpenFile | Kind::OpenFiles),
            directories: matches!(kind, Kind::OpenFolder),
            multiple: matches!(kind, Kind::OpenFiles),
            prompt: Some(request.spec.title.into()),
        });
        cx.spawn(async move |cx| {
            let _dialog = token;
            let result = prompt.await?;
            if remember && let Ok(Some(paths)) = &result {
                cx.update(|cx| record_last_folder(category, kind, paths, cx));
            }
            result
        })
    }

    #[cfg(not(test))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        let suggested_name = request.suggested_name.map(str::to_owned);
        cx.spawn(async move |cx| {
            let _dialog = token;
            #[cfg(target_os = "linux")]
            check_linux_dialog_backend()?;
            let starting_folder = cx
                .background_executor()
                .spawn(async move { resolve() })
                .await;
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
            if remember && let Some(paths) = &result {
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
    let resolve = starting_folder_resolver(&request, cx);
    let token = dialog_token(window, cx);

    #[cfg(test)]
    {
        let starting_folder = resolve();
        record_request(&request, &starting_folder, cx);
        let directory = starting_folder.unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&directory, request.suggested_name);
        cx.spawn(async move |cx| {
            let _dialog = token;
            let result = prompt.await?;
            if let Ok(Some(path)) = &result {
                cx.update(|cx| {
                    record_last_folder(category, Kind::SaveFile, std::slice::from_ref(path), cx)
                });
            }
            result
        })
    }

    #[cfg(not(test))]
    {
        let window_handle = window.window_handle();
        let spec = request.spec;
        let suggested_name = request.suggested_name.map(str::to_owned);
        cx.spawn(async move |cx| {
            let _dialog = token;
            #[cfg(target_os = "linux")]
            check_linux_dialog_backend()?;
            let starting_folder = cx
                .background_executor()
                .spawn(async move { resolve() })
                .await;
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
mod tests;
