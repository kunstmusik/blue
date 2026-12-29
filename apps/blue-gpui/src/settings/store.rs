//! Preferences are published once per Apply. The clean seed is built independently
//! of every open document and never contributes entries to project history.
use super::{
    MidiPreferences,
    manual::{self, DEFAULT_MANUAL_URL},
    project::ProjectDefaults,
};
use crate::{
    atomic_file,
    engine::{offline::command::DiskOutput, runtime::RuntimePreferences},
    zoom::preferences::{config_dir, seed_preference},
};
use blue_data::project::{
    MixerEdit, ProjectDocument, ProjectOpcodeStyle, ProjectOperation, ProjectPropertiesEdit,
};
use gpui_kit::{App, Context, Global, Subscription};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const SEED: &str = include_str!("../../samples/NewProject.blue");
const LIMIT: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Audio {
    pub sample_rate: String,
    pub ksmps: String,
    pub channels: String,
    pub use_zero_dbfs: bool,
    pub zero_dbfs: String,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            sample_rate: "44100".into(),
            ksmps: "64".into(),
            channels: "2".into(),
            use_zero_dbfs: true,
            zero_dbfs: "1".into(),
        }
    }
}

impl Audio {
    fn validate(&self, section: &str) -> Result<(), String> {
        for (name, value) in [
            ("Sample rate", &self.sample_rate),
            ("ksmps", &self.ksmps),
            ("Channels", &self.channels),
        ] {
            if !value.bytes().all(|c| c.is_ascii_digit())
                || !value.parse::<u32>().is_ok_and(|n| n > 0)
            {
                return Err(format!(
                    "{section} — {name} must be a positive whole number."
                ));
            }
        }
        if !self
            .zero_dbfs
            .parse::<f64>()
            .is_ok_and(|value| value.is_finite() && value > 0.)
        {
            return Err(format!(
                "{section} — 0dBFS must be a finite positive number."
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AudioMode {
    #[default]
    RenderOnPlay,
    AlwaysOn,
}

impl AudioMode {
    pub(crate) const ALL: [Self; 2] = [Self::RenderOnPlay, Self::AlwaysOn];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::RenderOnPlay => "Render on Play",
            Self::AlwaysOn => "Always On",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Defaults {
    #[serde(default)]
    pub project_audio_mode: AudioMode,
    pub author: String,
    pub mixer: bool,
    pub follow: bool,
    #[serde(default = "follow_on_start_default")]
    pub follow_on_start: bool,
    pub realtime: Audio,
    pub disk: Audio,
    #[serde(default)]
    pub disk_output: DiskOutput,
    #[serde(default)]
    pub runtime: RuntimePreferences,
    #[serde(default)]
    pub midi: MidiPreferences,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midi_import_sound_object: bool,
    /// Empty uses the helper that comes with the application.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub java_helper: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_python_lib: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub osc: Control,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mcp: Control,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub work_directory: String,
    #[serde(
        default = "default_manual_url",
        skip_serializing_if = "is_default_manual_url"
    )]
    pub manual_url: String,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub read_opcode_help_from_manual: bool,
    #[serde(default, skip_serializing_if = "is_default_project")]
    pub project: ProjectDefaults,
}

/// The saved state of a local control service. It never holds the access key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Control {
    pub enabled: bool,
    /// Zero is the service's usual port.
    #[serde(deserialize_with = "saved_port")]
    pub port: u16,
    /// What the credential store holds for MCP.
    pub key: SavedKey,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SavedKey {
    #[default]
    None,
    Saved,
    /// Rotation started. A stored key must not be used again.
    Revoked,
}

/// A value that is not a port number must not discard the other settings.
fn saved_port<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u16, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let port = value.as_u64().and_then(|port| u16::try_from(port).ok());
    Ok(port.unwrap_or(0))
}

fn is_default(control: &Control) -> bool {
    *control == Control::default()
}

fn is_default_project(project: &ProjectDefaults) -> bool {
    *project == ProjectDefaults::default()
}

fn default_manual_url() -> String {
    DEFAULT_MANUAL_URL.into()
}

fn is_default_manual_url(url: &String) -> bool {
    url == DEFAULT_MANUAL_URL
}

const fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

const fn follow_on_start_default() -> bool {
    true
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            author: String::new(),
            mixer: true,
            follow: true,
            follow_on_start: follow_on_start_default(),
            project_audio_mode: AudioMode::default(),
            realtime: Audio::default(),
            disk: Audio::default(),
            disk_output: DiskOutput::default(),
            runtime: RuntimePreferences::default(),
            midi: MidiPreferences::default(),
            midi_import_sound_object: false,
            java_helper: String::new(),
            user_python_lib: String::new(),
            osc: Control::default(),
            mcp: Control::default(),
            work_directory: String::new(),
            manual_url: default_manual_url(),
            read_opcode_help_from_manual: true,
            project: ProjectDefaults::default(),
        }
    }
}

impl Defaults {
    pub(crate) fn project_xml(&self) -> Result<String, String> {
        self.project.validate()?;
        self.realtime.validate("Realtime Render")?;
        self.disk.validate("Disk Render")?;
        self.disk_output.validate()?;
        if self.author.contains(['\n', '\r', '\t']) {
            return Err("Enter the author on a single line.".into());
        }
        let mut doc = ProjectDocument::default();
        if !doc.load_xml(SEED, "New Project", "new-project").ok {
            return Err("Could not load the New Project template.".into());
        }
        doc.apply_new_project_defaults(&self.project.to_new_project_defaults())
            .map_err(|e| format!("Invalid project defaults: {e}"))?;
        let props = doc.project_properties_patch(ProjectPropertiesEdit {
            author: Some(self.author.clone()),
            sample_rate: Some(self.realtime.sample_rate.clone()),
            ksmps: Some(self.realtime.ksmps.clone()),
            channels: Some(self.realtime.channels.clone()),
            use_zero_db: Some(self.realtime.use_zero_dbfs),
            zero_db: Some(self.realtime.zero_dbfs.clone()),
            disk_sample_rate: Some(self.disk.sample_rate.clone()),
            disk_ksmps: Some(self.disk.ksmps.clone()),
            disk_channels: Some(self.disk.channels.clone()),
            disk_use_zero_db: Some(self.disk.use_zero_dbfs),
            disk_zero_db: Some(self.disk.zero_dbfs.clone()),
            disk_amps: Some(self.disk_output.note_amps),
            disk_range: Some(self.disk_output.out_of_range),
            disk_warnings: Some(self.disk_output.warnings),
            disk_benchmark: Some(self.disk_output.benchmark),
            disk_advanced: Some(self.disk_output.advanced.clone()),
            ..Default::default()
        });
        doc.submit(ProjectOperation::ProjectProperties(props))
            .map_err(|_| "Invalid project defaults. Check the author and audio fields.")?;
        let mixer = doc.mixer_patch(MixerEdit::SetEnabled {
            enabled: self.mixer,
        });
        doc.submit(ProjectOperation::Mixer(mixer))
            .map_err(|_| "Could not initialize the mixer.")?;
        Ok(doc.project().ok_or("Missing project template.")?.save_xml())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    defaults: Defaults,
}

struct Store {
    path: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
    defaults: Defaults,
    warning: Option<String>,
    /// A control setting in memory has not reached the disk.
    unpublished: bool,
    // Shared by all windows. Only loading a valid profile can arm startup.
    midi_startup: std::cell::Cell<bool>,
}
impl Global for Store {}

fn read(path: &std::path::Path) -> io::Result<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other("Settings file too large"));
    }
    Ok(Some(bytes))
}

impl Store {
    fn open_profile(dir: &Path) -> Self {
        let target = dir.join("desktop-settings.json");
        // Electron also uses Blue/program-settings.json. Accept only a complete
        // validated desktop v1 envelope, preferring the more recent location.
        if !target.try_exists().unwrap_or(true) {
            for source in [
                dir.join("program-settings.json"),
                dir.with_file_name("blue-gpui")
                    .join("program-settings.json"),
            ] {
                if !source.symlink_metadata().is_ok_and(|m| m.is_file()) {
                    continue;
                }
                if let Some(bytes) = Self::open(Some(source)).bytes {
                    if let Err(error) = seed_preference(&target, &bytes) {
                        eprintln!("Cannot migrate {}: {error}", target.display());
                    }
                    break;
                }
            }
        }
        // Read the winning file even when another instance created it first.
        Self::open(Some(target))
    }

    fn open(path: Option<PathBuf>) -> Self {
        let mut store = Self {
            path,
            bytes: None,
            defaults: Defaults::default(),
            warning: None,
            unpublished: false,
            midi_startup: Default::default(),
        };
        if let Err(e) = store.load() {
            store.warning = Some(format!("Using defaults. {e} Settings were left untouched."));
        }
        store
    }

    fn load(&mut self) -> Result<(), String> {
        let path = self.path.as_ref().ok_or("No settings folder available.")?;
        if let Some(bytes) = read(path).map_err(|_| "Could not read the settings file.")? {
            let file: File =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid settings file.")?;
            if file.version != 1 {
                return Err("Unrecognized settings version.".into());
            }
            file.defaults.project_xml()?;
            file.defaults.runtime.validate()?;
            file.defaults.midi.validate()?;
            self.midi_startup
                .set(file.defaults.midi.startup().next().is_some());
            self.defaults = file.defaults;
            self.bytes = Some(bytes);
        }
        Ok(())
    }

    fn publish(&mut self, defaults: &Defaults) -> Result<(), String> {
        if let Some(warning) = &self.warning {
            return Err(warning.clone());
        }
        defaults.project_xml()?;
        defaults.runtime.validate()?;
        defaults.midi.validate()?;
        if !defaults.java_helper.is_empty() && !Path::new(&defaults.java_helper).is_absolute() {
            return Err("Choose the Java helper with its full path.".into());
        }
        if defaults.work_directory != self.defaults.work_directory
            && !defaults.work_directory.is_empty()
            && (!Path::new(&defaults.work_directory).is_absolute()
                || defaults.work_directory.contains(['\n', '\r', '\0']))
        {
            return Err("Enter the full path to the Work Directory or leave it blank.".into());
        }
        if !defaults.user_python_lib.is_empty()
            && !Path::new(&defaults.user_python_lib).is_absolute()
        {
            return Err("Enter the full path to the Python library folder.".into());
        }
        let mut defaults = defaults.clone();
        // A value edited on disk must not block saving the other settings.
        if defaults.manual_url != self.defaults.manual_url {
            defaults.manual_url = manual::normalize(&defaults.manual_url)?;
        }
        let bytes = serde_json::to_vec_pretty(&File {
            version: 1,
            defaults: defaults.clone(),
        })
        .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("Settings exceed the 64 KiB limit.".into());
        }
        let path = self.path.as_ref().ok_or("No settings folder available.")?;
        // Preserve the draft on failure. File errors can contain private paths.
        let blocked = "Could not save settings. Check disk space and folder permissions, then try saving again.";
        fs::create_dir_all(path.parent().ok_or("Invalid settings folder.")?)
            .map_err(|_| blocked)?;
        let next = atomic_file::stage(path, |file| file.write_all(&bytes)).map_err(|_| blocked)?;
        if read(path).map_err(|_| blocked)? != self.bytes {
            return Err("Settings changed on disk. Restart Blue before applying changes.".into());
        }
        if self.bytes.is_some() {
            next.persist(path)
        } else {
            next.persist_noclobber(path)
        }
        .map_err(|_| blocked)?;
        self.bytes = Some(bytes);
        if self.defaults.midi != defaults.midi {
            self.midi_startup.set(false);
        }
        self.defaults = defaults;
        self.unpublished = false;
        Ok(())
    }
}

/// Where Blue keeps its own files, beside the settings.
pub(crate) fn folder(cx: &App) -> Option<PathBuf> {
    let store = cx.try_global::<Store>()?;
    Some(store.path.as_ref()?.parent()?.to_path_buf())
}

pub(crate) fn install(cx: &mut App) {
    cx.set_global(match config_dir() {
        Some(dir) => Store::open_profile(&dir),
        None => Store::open(None),
    });
}
#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
pub(crate) fn install_at(path: PathBuf, cx: &mut App) {
    cx.set_global(Store::open(Some(path)));
}

#[cfg(test)]
pub(crate) fn install_disk_output(disk_output: DiskOutput, cx: &mut App) {
    let mut store = Store::open(None);
    store.defaults.disk_output = disk_output;
    cx.set_global(store);
}

pub(crate) fn current(cx: &App) -> Defaults {
    cx.try_global::<Store>()
        .map(|s| s.defaults.clone())
        .unwrap_or_default()
}
pub(crate) fn audio_mode(cx: &App) -> AudioMode {
    cx.try_global::<Store>()
        .map(|store| store.defaults.project_audio_mode)
        .unwrap_or_default()
}

pub(crate) fn observe_audio_mode<T: 'static>(
    cx: &mut Context<T>,
    mut changed: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    let mut previous = audio_mode(cx);
    cx.observe_global::<Store>(move |this, cx| {
        let next = audio_mode(cx);
        if previous != next {
            previous = next;
            changed(this, cx);
        }
    })
}

pub(crate) fn save_audio_mode(mode: AudioMode, cx: &mut App) -> Result<(), String> {
    if audio_mode(cx) == mode {
        return Ok(());
    }
    save(
        &Defaults {
            project_audio_mode: mode,
            ..current(cx)
        },
        cx,
    )
}

pub(crate) fn follow_preferences(cx: &App) -> (bool, bool) {
    cx.try_global::<Store>()
        .map_or((true, follow_on_start_default()), |store| {
            (store.defaults.follow, store.defaults.follow_on_start)
        })
}

pub(crate) fn observe_follow<T: 'static>(
    cx: &mut Context<T>,
    changed: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    cx.observe_global::<Store>(changed)
}

pub(crate) fn runtime_preferences(cx: &App) -> RuntimePreferences {
    cx.try_global::<Store>()
        .map(|s| s.defaults.runtime.clone())
        .unwrap_or_default()
}

pub(crate) fn manual_url(cx: &App) -> String {
    cx.try_global::<Store>()
        .map_or_else(default_manual_url, |s| s.defaults.manual_url.clone())
}

pub(crate) fn read_opcode_help_from_manual(cx: &App) -> bool {
    cx.try_global::<Store>()
        .is_none_or(|s| s.defaults.read_opcode_help_from_manual)
}

pub(crate) fn default_udo_style(cx: &App) -> ProjectOpcodeStyle {
    cx.try_global::<Store>()
        .map_or(ProjectOpcodeStyle::Modern, |s| {
            s.defaults.project.udo_style.to_project_style()
        })
}

pub(crate) fn midi_startup_pending(cx: &App) -> bool {
    cx.try_global::<Store>()
        .is_some_and(|store| store.midi_startup.get())
}

pub(crate) fn take_midi_startup(cx: &App) -> bool {
    cx.try_global::<Store>()
        .is_some_and(|store| store.midi_startup.replace(false))
}

pub(crate) fn midi_preferences(cx: &App) -> MidiPreferences {
    cx.try_global::<Store>()
        .map(|s| s.defaults.midi.clone())
        .unwrap_or_default()
}

pub(crate) fn observe_midi<T: 'static>(
    cx: &mut Context<T>,
    changed: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    cx.observe_global::<Store>(changed)
}

pub(crate) fn save_follow(follow: bool, follow_on_start: bool, cx: &mut App) -> Result<(), String> {
    if follow_preferences(cx) == (follow, follow_on_start) {
        return Ok(());
    }
    let mut defaults = current(cx);
    defaults.follow = follow;
    defaults.follow_on_start = follow_on_start;
    save(&defaults, cx)
}

/// Save a control service's state at once, apart from the Settings draft. The
/// change applies to this session even when it cannot be saved.
pub(crate) fn save_control(change: impl FnOnce(&mut Defaults), cx: &mut App) -> Result<(), String> {
    if !cx.has_global::<Store>() {
        cx.set_global(Store::open(None));
    }
    let mut next = current(cx);
    change(&mut next);
    if next == current(cx) && !cx.global::<Store>().unpublished {
        return Ok(());
    }
    let store = cx.global_mut::<Store>();
    let result = store.publish(&next);
    // A change that is only in memory is written again on the next save.
    store.unpublished = result.is_err();
    store.defaults.osc = next.osc;
    store.defaults.mcp = next.mcp;
    result
}

pub(super) fn warning(cx: &App) -> Option<String> {
    cx.try_global::<Store>().and_then(|s| s.warning.clone())
}
pub(super) fn save(value: &Defaults, cx: &mut App) -> Result<(), String> {
    if !cx.has_global::<Store>() {
        return Err("Settings storage is unavailable.".into());
    }
    cx.global_mut::<Store>().publish(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_profile_does_not_block_desktop_apply_or_change_shared_files() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("Blue");
        fs::create_dir(&dir).unwrap();
        let shared = dir.join("program-settings.json");
        let sqlite = dir.join("blue_libraries.sqlite");
        let electron = r#"{"version":3,"general":{"author":"Electron"}}"#;
        fs::write(&shared, electron).unwrap();
        fs::write(&sqlite, b"unchanged").unwrap();

        let mut store = Store::open_profile(&dir);
        assert!(store.warning.is_none());
        assert!(!dir.join("desktop-settings.json").exists());
        let mut next = store.defaults.clone();
        next.author = "Desktop".into();
        store.publish(&next).unwrap();
        assert_eq!(Store::open_profile(&dir).defaults, next);
        assert_eq!(fs::read_to_string(shared).unwrap(), electron);
        assert_eq!(fs::read(sqlite).unwrap(), b"unchanged");
    }

    #[test]
    fn migration_prefers_recent_valid_desktop_profiles_without_overwriting_any_file() {
        for (version, expected) in [(1, "recent"), (3, "older")] {
            let home = tempfile::tempdir().unwrap();
            let dir = home.path().join("Blue");
            let old = home.path().join("blue-gpui");
            fs::create_dir(&dir).unwrap();
            fs::create_dir(&old).unwrap();
            let profile = |version, author: &str| {
                serde_json::to_vec(&File {
                    version,
                    defaults: Defaults {
                        author: author.into(),
                        ..Defaults::default()
                    },
                })
                .unwrap()
            };
            let older = old.join("program-settings.json");
            let recent = dir.join("program-settings.json");
            let target = dir.join("desktop-settings.json");
            fs::write(&older, profile(1, "older")).unwrap();
            fs::write(&recent, profile(version, "recent")).unwrap();

            let mut store = Store::open_profile(&dir);
            assert_eq!(store.defaults.author, expected);
            assert_eq!(fs::read(&target).unwrap(), profile(1, expected));
            let mut next = store.defaults.clone();
            next.author = "updated".into();
            store.publish(&next).unwrap();
            assert_eq!(Store::open_profile(&dir).defaults, next);
            fs::write(&target, b"broken").unwrap();
            assert!(Store::open_profile(&dir).warning.is_some());
            assert_eq!(fs::read(target).unwrap(), b"broken");
            assert_eq!(fs::read(older).unwrap(), profile(1, "older"));
            assert_eq!(fs::read(recent).unwrap(), profile(version, "recent"));
        }
    }

    #[test]
    fn apply_restart_and_competing_writer_preserve_both_profiles() {
        let home = tempfile::tempdir().unwrap();
        let path = Some(home.path().join("program-settings.json"));
        let mut store = Store::open(path.clone());
        let mut changed = store.defaults.clone();
        changed.author = "A & B <🎵>".into();
        changed.mixer = false;
        changed.follow = false;
        changed.realtime.sample_rate = "48000".into();
        changed.disk.channels = "4".into();
        changed.disk.ksmps = "32".into();
        store.publish(&changed).unwrap();
        assert_eq!(Store::open(path.clone()).defaults, changed);
        let xml = changed.project_xml().unwrap();
        for part in [
            "A &amp; B &lt;🎵",
            "<sampleRate>48000",
            "<diskChannels>4",
            "<diskKsmps>32",
            "<enabled>false",
        ] {
            assert!(xml.contains(part), "{part}");
        }
        let mut peer = Store::open(path.clone());
        peer.publish(&Defaults::default()).unwrap();
        assert!(store.publish(&changed).is_err());
        assert_eq!(store.defaults, changed);
        assert_eq!(Store::open(path).defaults, Defaults::default());
    }

    #[test]
    fn legacy_follow_off_migrates_and_both_preferences_round_trip_independently() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("program-settings.json");
        let mut legacy = serde_json::to_value(File {
            version: 1,
            defaults: Defaults {
                follow: false,
                ..Defaults::default()
            },
        })
        .unwrap();
        legacy["defaults"]
            .as_object_mut()
            .unwrap()
            .remove("follow_on_start");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let mut store = Store::open(Some(path.clone()));
        assert!(store.warning.is_none());
        assert!(!store.defaults.follow);
        assert!(store.defaults.follow_on_start);
        let mut next = store.defaults.clone();
        let xml = next.project_xml().unwrap();
        for (follow, on_start) in [(false, false), (true, false), (false, true)] {
            next.follow = follow;
            next.follow_on_start = on_start;
            store.publish(&next).unwrap();
            assert_eq!(Store::open(Some(path.clone())).defaults, next);
            assert_eq!(next.project_xml().unwrap(), xml);
        }
    }

    #[test]
    fn a_new_project_mixes_like_electrons() {
        use blue_data::project::{
            ArrangementEdit, LayerEdit, ProjectOperation, ScoreGroupType, StructureEdit,
        };

        let xml = Defaults::default().project_xml().unwrap();
        for part in [
            r#"<mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">"#,
            "<enabled>true</enabled>",
            r#"<score trackLayerMuteSoloMode="audio">"#,
        ] {
            assert!(xml.contains(part), "{part}");
        }
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "New Project", "new-project").ok);
        let add = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Add {}));
        doc.submit(add).unwrap();
        let group = StructureEdit::AddGroup {
            index: 1,
            group_type: ScoreGroupType::Track,
        };
        let group = ProjectOperation::Structure(doc.structure_patch(group));
        doc.submit(group).unwrap();
        let xml = doc.project().unwrap().save_xml();
        // The first Track, the added one and the instrument each have a strip.
        for channel in [
            r#"<channel association="blue-track-0">"#,
            r#"<channel association="blue-track-1">"#,
            r#"<channel association="1">
        <name>untitled</name>
        <outChannel>Master</outChannel>"#,
        ] {
            assert!(xml.contains(channel), "{channel}");
        }
        // Track Mute and Solo work the strip.
        for layer in doc.editable_score_layers() {
            for edit in [
                LayerEdit::SetMuted { muted: true },
                LayerEdit::SetSolo { solo: true },
            ] {
                let patch = doc.layer_patch(layer.id.clone(), edit);
                assert!(
                    doc.submit(ProjectOperation::Layer(patch))
                        .unwrap()
                        .is_some()
                );
            }
        }
        let channels = doc.mixer_snapshot().channels;
        let tracks: Vec<_> = channels
            .iter()
            .filter(|c| c.association.starts_with("blue-track"))
            .collect();
        assert!(tracks.len() == 2 && tracks.iter().all(|c| c.muted && c.solo));
        assert!(doc.to_realtime_engine_plan().is_ok());
    }

    #[test]
    fn realtime_output_prefs_upgrade_old_profiles_and_leave_project_xml_unchanged() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings");
        let mut legacy = serde_json::to_value(File {
            version: 1,
            defaults: Defaults::default(),
        })
        .unwrap();
        let fields = legacy["defaults"].as_object_mut().unwrap();
        fields.remove("runtime");
        fields.remove("midi");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let mut store = Store::open(Some(path.clone()));
        assert_eq!(store.defaults.runtime.output.device, "dac");
        let original = store.defaults.project_xml().unwrap();
        let mut next = store.defaults.clone();
        next.runtime.output.module = Some("alsa".into());
        next.runtime.output.device = "dac:hw:0,1".into();
        next.runtime.output.identity = Some(blue_host::engine::audio_io::OutputIdentity {
            display_name: "USB".into(),
            interface_name: None,
            max_channels: None,
        });
        next.runtime.engine = home.path().join("Blue Engine").display().to_string();
        next.runtime.library = home.path().join("Csound Library").display().to_string();
        store.publish(&next).unwrap();
        let reopened = Store::open(Some(path.clone()));
        assert_eq!(reopened.defaults, next);
        assert_eq!(reopened.defaults.project_xml().unwrap(), original);
        let saved = fs::read(&path).unwrap();
        next.runtime.output.device = "render.wav".into();
        assert!(store.publish(&next).is_err());
        assert_eq!(fs::read(path).unwrap(), saved);
    }

    #[test]
    fn disk_output_upgrades_old_profiles_seeds_new_projects_and_rejects_bad_values() {
        use crate::engine::offline::command::{Container, SampleFormat};
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings");
        let mut legacy = serde_json::to_value(File {
            version: 1,
            defaults: Defaults {
                author: "kept".into(),
                ..Defaults::default()
            },
        })
        .unwrap();
        legacy["defaults"]
            .as_object_mut()
            .unwrap()
            .remove("disk_output");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let mut store = Store::open(Some(path.clone()));
        assert!(store.warning.is_none());
        assert_eq!(store.defaults.author, "kept");
        assert_eq!(store.defaults.disk_output, DiskOutput::default());

        let original = store.defaults.project_xml().unwrap();
        let mut next = store.defaults.clone();
        let output = &mut next.disk_output;
        output.format = Container::Aiff;
        output.sample = SampleFormat::Float;
        output.peak = false;
        output.dither = true;
        output.rewrite_header = false;
        output.displays_disabled = false;
        output.open_command = "edit $outfile".into();
        store.publish(&next).unwrap();
        assert_eq!(Store::open(Some(path.clone())).defaults, next);
        assert_eq!(next.project_xml().unwrap(), original);

        let saved = fs::read(&path).unwrap();
        for change in [
            (|o: &mut DiskOutput| o.format = Container::Flac) as fn(&mut DiskOutput),
            |o| o.open_command = "edit \"$outfile".into(),
            |o| o.advanced = "'".into(),
        ] {
            let mut invalid = next.clone();
            change(&mut invalid.disk_output);
            assert!(store.publish(&invalid).is_err());
            assert_eq!(store.defaults, next);
            assert_eq!(fs::read(&path).unwrap(), saved);
        }

        let output = &mut next.disk_output;
        output.note_amps = false;
        output.out_of_range = false;
        output.warnings = false;
        output.benchmark = false;
        output.advanced = "-b1024".into();
        let xml = next.project_xml().unwrap();
        for part in [
            "<diskNoteAmpsEnabled>false",
            "<diskOutOfRangeEnabled>false",
            "<diskWarningsEnabled>false",
            "<diskBenchmarkEnabled>false",
            "<diskAdvancedSettings>-b1024<",
        ] {
            assert!(xml.contains(part), "{part}");
        }
    }

    #[test]
    fn invalid_drafts_and_future_or_broken_settings_are_never_published() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings");
        let mut store = Store::open(Some(path.clone()));
        for input in ["0", "NaN", "inf", "-1", "1\n", "0.0"] {
            let mut defaults = Defaults::default();
            defaults.disk.zero_dbfs = input.into();
            assert!(store.publish(&defaults).is_err());
            defaults.disk = Audio::default();
            defaults.realtime.sample_rate = input.into();
            assert!(store.publish(&defaults).is_err());
        }
        assert!(!path.exists());
        for data in [
            b"{".to_vec(),
            serde_json::to_vec(&File {
                version: 2,
                defaults: Defaults::default(),
            })
            .unwrap(),
        ] {
            fs::write(&path, &data).unwrap();
            let mut broken = Store::open(Some(path.clone()));
            assert!(broken.warning.is_some());
            assert!(broken.publish(&Defaults::default()).is_err());
            assert_eq!(fs::read(&path).unwrap(), data);
        }
    }

    #[test]
    fn project_defaults_upgrade_round_trip_omit_default_and_validate() {
        use super::super::project::{
            DefaultLayerGroup, DefaultUdoStyle, ProjectDefaults, SmpteFormatChoice,
            SnapValueChoice, TimeBaseChoice,
        };
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("program-settings.json");
        let mut legacy = serde_json::to_value(File {
            version: 1,
            defaults: Defaults {
                author: "legacy".into(),
                ..Defaults::default()
            },
        })
        .unwrap();
        legacy["defaults"]
            .as_object_mut()
            .unwrap()
            .remove("project");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let mut store = Store::open(Some(path.clone()));
        assert!(store.warning.is_none());
        assert_eq!(store.defaults.author, "legacy");
        assert_eq!(store.defaults.project, ProjectDefaults::default());

        let mut next = store.defaults.clone();
        next.project = ProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_default: 4,
            udo_style: DefaultUdoStyle::Classic,
            primary_time_base: TimeBaseChoice::Bbt,
            secondary_ruler_enabled: true,
            secondary_time_base: TimeBaseChoice::Smpte,
            snap_enabled: true,
            snap_value: SnapValueChoice::Eighth,
            smpte_format: SmpteFormatChoice::Fps29_97Df,
        };
        store.publish(&next).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"project\""));
        assert_eq!(Store::open(Some(path.clone())).defaults, next);

        let saved_bytes = fs::read(&path).unwrap();
        let mut invalid = next.clone();
        invalid.project.layer_height_default = 9;
        assert!(store.publish(&invalid).is_err());
        assert_eq!(store.defaults, next);
        assert_eq!(fs::read(&path).unwrap(), saved_bytes);

        next.project = ProjectDefaults::default();
        store.publish(&next).unwrap();
        let reset_raw = fs::read_to_string(&path).unwrap();
        assert!(!reset_raw.contains("\"project\""));
    }

    #[test]
    fn project_xml_applies_track_and_sound_object_defaults_cleanly() {
        use super::super::project::{
            DefaultLayerGroup, ProjectDefaults, SmpteFormatChoice, SnapValueChoice, TimeBaseChoice,
        };
        // Track case
        let track_defaults = Defaults {
            project: ProjectDefaults {
                layer_group: DefaultLayerGroup::Track,
                layer_height_default: 5,
                primary_time_base: TimeBaseChoice::Bbt,
                secondary_ruler_enabled: true,
                secondary_time_base: TimeBaseChoice::Smpte,
                snap_enabled: true,
                snap_value: SnapValueChoice::Eighth,
                smpte_format: SmpteFormatChoice::Fps29_97Df,
                ..ProjectDefaults::default()
            },
            ..Defaults::default()
        };
        let track_xml = track_defaults.project_xml().unwrap();
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&track_xml, "track.blue", "track");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        let transport = doc.transport().unwrap();
        assert_eq!(transport.ruler_formats(), ["BBT", "SMPTE"]);
        assert!(transport.secondary_ruler_enabled());
        assert_eq!(transport.smpte_frame_rate(), 29.97);
        assert_eq!(transport.smpte_at(60.06).as_deref(), Some("00:01:00;02"));
        let markers = doc.marker_state().unwrap();
        assert!(markers.snap_enabled);
        assert_eq!(markers.snap_value, "EIGHTH");
        assert!(track_xml.contains("<defaultHeightIndex>5</defaultHeightIndex>"));
        assert!(track_xml.contains(r#"heightIndex="5""#));

        // SoundObject case
        let poly_defaults = Defaults {
            project: ProjectDefaults {
                layer_group: DefaultLayerGroup::SoundObject,
                layer_height_default: 3,
                primary_time_base: TimeBaseChoice::Time,
                secondary_ruler_enabled: false,
                secondary_time_base: TimeBaseChoice::Beats,
                snap_enabled: false,
                snap_value: SnapValueChoice::Sixteenth,
                smpte_format: SmpteFormatChoice::Fps23_976,
                ..ProjectDefaults::default()
            },
            ..Defaults::default()
        };
        let poly_xml = poly_defaults.project_xml().unwrap();
        assert!(!poly_xml.contains("blue-track-group-0"));
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&poly_xml, "poly.blue", "poly");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        let transport = doc.transport().unwrap();
        assert_eq!(transport.ruler_formats(), ["TIME", "BEATS"]);
        assert!(!transport.secondary_ruler_enabled());
        assert_eq!(transport.smpte_frame_rate(), 23.976);
        let markers = doc.marker_state().unwrap();
        assert!(!markers.snap_enabled);
        assert!(poly_xml.contains("SoundObject Layer Group"));
        assert!(poly_xml.contains("<defaultHeightIndex>3</defaultHeightIndex>"));
        assert!(poly_xml.contains(r#"heightIndex="3""#));
    }

    #[test]
    fn invalid_on_disk_project_defaults_warn_and_fall_back_safely() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("program-settings.json");
        let base = serde_json::to_value(File {
            version: 1,
            defaults: Defaults::default(),
        })
        .unwrap();
        for bad_project in [
            serde_json::json!({ "layer_height_default": 9 }),
            serde_json::json!({ "udo_style": "BOGUS" }),
            serde_json::json!({ "unexpected_key": true }),
        ] {
            let mut file = base.clone();
            file["defaults"]["project"] = bad_project.clone();
            let raw = serde_json::to_vec(&file).unwrap();
            fs::write(&path, &raw).unwrap();
            let mut store = Store::open(Some(path.clone()));
            assert!(
                store.warning.is_some(),
                "expected warning for {bad_project}"
            );
            assert_eq!(store.defaults, Defaults::default());
            assert!(store.publish(&Defaults::default()).is_err());
            assert_eq!(fs::read(&path).unwrap(), raw);
        }
    }

    #[gpui_kit::test]
    fn default_udo_style_is_modern_without_store(cx: &mut gpui_kit::TestAppContext) {
        assert_eq!(
            cx.read(default_udo_style),
            blue_data::project::ProjectOpcodeStyle::Modern
        );
    }
}
