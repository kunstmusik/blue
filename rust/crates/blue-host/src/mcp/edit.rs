//! Electron's write, transport and render tools: their arguments, and the edits
//! over a copy of the project. The host asks permission and publishes the copy.
//! Mirrors packages/blue-app/src/main/mcp-tools.ts and mcp-bridge.ts.
use super::Failure;
use blue_data::project::{
    ArrangementEdit, AudioClipEdit, ChangeKind, EditError, InstrumentEdit, ObjectPropertyEdit,
    ProjectDocument, ProjectEdit, ProjectOperation, ProjectPropertiesEdit, ScoreEntryTarget,
    ScoreLayerInspectionError, SelectionEdit, SelectionMove, UndoRecord,
};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

const MAX_RECEIPT_TEXT: usize = 512;
const MAX_INSTRUMENT_ID: usize = 200;
const MAX_PATH_ELEMENT: usize = 10_000;
const MAX_PATH_LEN: usize = 32;
const MAX_OBJECT_INDEX: usize = 100_000;
const MAX_NAME: usize = 1000;
const MAX_NOTES: usize = 200_000;
const MAX_KSMPS: u64 = 0x7fff_ffff;
const MAX_CHANNELS: u64 = 256;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const MAX_FILENAME: usize = 255;
const MAX_SCORE_LAYER_OBJECTS: usize = 50_000;

pub const UPDATE_CODE: &str = "update_instrument_code";
pub const UPSERT: &str = "upsert_instrument";
pub const UPDATE_OBJECT: &str = "update_score_object";
pub const SET_PROPERTIES: &str = "set_project_properties";
pub const PLAY: &str = "transport_play";
pub const STOP: &str = "transport_stop";
pub const RENDER: &str = "render_to_disk";

/// What the user allows, each on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Edit,
    Playback,
    Render,
}

/// The project state a client read before asking for a change.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Receipt {
    pub document_id: String,
    pub revision: u64,
    pub state_id: String,
}

impl Receipt {
    pub fn check(&self, document: &ProjectDocument, state_id: &str) -> Result<(), Failure> {
        if self.document_id == document.document_id()
            && self.revision == u64::from(document.revision())
            && self.state_id == state_id
        {
            return Ok(());
        }
        Err(Failure::new(
            "CONFLICT",
            "The expected project receipt is stale. Reread the current project receipt and retry.",
        ))
    }
}

/// A tool that needs the user's permission.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub expected: Receipt,
    pub action: Action,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Edit(Edit),
    Play,
    Stop,
    /// `choose` asks the user for the folder instead of the project's.
    Render {
        filename: String,
        choose: bool,
    },
}

impl Change {
    pub fn permission(&self) -> Permission {
        match self.action {
            Action::Edit(_) => Permission::Edit,
            Action::Play | Action::Stop => Permission::Playback,
            Action::Render { .. } => Permission::Render,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Edit {
    Code {
        instrument_id: String,
        changes: CodeChanges,
    },
    Instrument {
        instrument_id: String,
        changes: InstrumentChanges,
    },
    ScoreObject {
        locator: ScoreLocator,
        changes: ObjectChanges,
    },
    Properties(PropertyChanges),
}

/// zod's `optional` rejects an explicit null.
fn present<'de, D: Deserializer<'de>, V: Deserialize<'de>>(d: D) -> Result<Option<V>, D::Error> {
    V::deserialize(d).map(Some)
}

macro_rules! changes {
    ($name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        #[derive(Debug, Default, Deserialize, PartialEq)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name {
            $(#[serde(default, deserialize_with = "present")] pub $field: Option<$ty>,)+
        }
    };
}

changes!(CodeChanges {
    text: String,
    instrument_text: String,
    always_on_instrument_text: String,
    global_orc: String,
    global_sco: String,
});
changes!(InstrumentChanges {
    name: String,
    enabled: bool,
});
changes!(ObjectChanges {
    start: f64,
    duration: f64,
    name: String,
    text: String,
});
/// zod's `int` also takes a number written as `48000.0`.
fn integer<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    let number = f64::deserialize(d)?;
    (number.fract() == 0. && (0. ..=MAX_SAFE_INTEGER as f64).contains(&number))
        .then_some(Some(number as u64))
        .ok_or_else(|| serde::de::Error::custom("Expected an integer"))
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropertyChanges {
    #[serde(default, deserialize_with = "present")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub author: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "integer")]
    pub sample_rate: Option<u64>,
    #[serde(default, deserialize_with = "integer")]
    pub ksmps: Option<u64>,
    #[serde(default, deserialize_with = "integer")]
    pub nchnls: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreLocator {
    pub layer_group_path: Vec<usize>,
    pub layer_index: usize,
    pub object_index: usize,
}

/// zod counts a string's length in UTF-16 units.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn bounded_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && length(text) <= max
}

/// Serde also takes a sequence for a struct. Every record here is named.
fn record<T: serde::de::DeserializeOwned>(value: Value) -> Option<T> {
    value.is_object().then_some(())?;
    serde_json::from_value(value).ok()
}

/// `changes` of a tool, with at least one member.
fn changed<T: serde::de::DeserializeOwned + Default + PartialEq>(value: Value) -> Option<T> {
    record::<T>(value).filter(|changes| *changes != T::default())
}

/// The change a write, transport or render tool asks for, or `None` where
/// Electron's schema rejects the arguments.
pub(super) fn parse(name: &str, arguments: Value) -> Option<Change> {
    let Value::Object(mut arguments) = arguments else {
        return None;
    };
    let expected: Receipt = record(arguments.remove("expected")?)?;
    if ![&expected.document_id, &expected.state_id]
        .iter()
        .all(|text| bounded_text(text, MAX_RECEIPT_TEXT))
        || expected.revision > MAX_SAFE_INTEGER
    {
        return None;
    }
    let action = match name {
        UPDATE_CODE => {
            let instrument_id = instrument_id(&mut arguments)?;
            Action::Edit(Edit::Code {
                instrument_id,
                changes: changed(arguments.remove("changes")?)?,
            })
        }
        UPSERT => {
            let instrument_id = instrument_id(&mut arguments)?;
            let changes: InstrumentChanges = changed(arguments.remove("changes")?)?;
            if !csound_instrument_id(&instrument_id)
                || changes
                    .name
                    .as_deref()
                    .is_some_and(|name| !bounded_text(name, MAX_INSTRUMENT_ID))
            {
                return None;
            }
            Action::Edit(Edit::Instrument {
                instrument_id,
                changes,
            })
        }
        UPDATE_OBJECT => {
            let locator: ScoreLocator = record(arguments.remove("locator")?)?;
            let changes: ObjectChanges = changed(arguments.remove("changes")?)?;
            let path = &locator.layer_group_path;
            if path.is_empty()
                || path.len() > MAX_PATH_LEN
                || path.len() % 2 != 1
                || path.iter().any(|&index| index > MAX_PATH_ELEMENT)
                || locator.layer_index > MAX_PATH_ELEMENT
                || locator.object_index > MAX_OBJECT_INDEX
                || changes.start.is_some_and(|start| start < 0.)
                || changes.duration.is_some_and(|duration| duration <= 0.)
                || changes
                    .name
                    .as_deref()
                    .is_some_and(|name| length(name) > MAX_NAME)
            {
                return None;
            }
            Action::Edit(Edit::ScoreObject { locator, changes })
        }
        SET_PROPERTIES => {
            let changes: PropertyChanges = changed(arguments.remove("changes")?)?;
            let short =
                |text: &Option<String>, max| text.as_deref().is_none_or(|text| length(text) <= max);
            let within = |value: Option<u64>, max| value.is_none_or(|v| (1..=max).contains(&v));
            if !short(&changes.title, MAX_NAME)
                || !short(&changes.author, MAX_NAME)
                || !short(&changes.notes, MAX_NOTES)
                || !within(changes.sample_rate, MAX_SAFE_INTEGER)
                || !within(changes.ksmps, MAX_KSMPS)
                || !within(changes.nchnls, MAX_CHANNELS)
            {
                return None;
            }
            Action::Edit(Edit::Properties(changes))
        }
        PLAY => Action::Play,
        STOP => Action::Stop,
        RENDER => {
            let Value::String(filename) = arguments.remove("filename")? else {
                return None;
            };
            let choose = match arguments.remove("destination") {
                None => false,
                Some(value) => match value.as_str()? {
                    "project" => false,
                    "choose" => true,
                    _ => return None,
                },
            };
            if filename.is_empty()
                || length(&filename) > MAX_FILENAME
                || wav_filename(&filename).is_err()
            {
                return None;
            }
            Action::Render { filename, choose }
        }
        _ => return None,
    };
    arguments.is_empty().then_some(Change { expected, action })
}

fn instrument_id(arguments: &mut Map<String, Value>) -> Option<String> {
    match arguments.remove("instrumentId")? {
        Value::String(id) if bounded_text(&id, MAX_INSTRUMENT_ID) => Some(id),
        _ => None,
    }
}

fn csound_instrument_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    match bytes.next() {
        Some(b'1'..=b'9') => bytes.all(|byte| byte.is_ascii_digit()),
        Some(byte) if byte.is_ascii_alphabetic() || byte == b'_' => {
            bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        }
        _ => false,
    }
}

/// A plain name for a new WAV file that is safe on every platform. Electron's
/// `validateMcpWavFilename`.
pub fn wav_filename(filename: &str) -> Result<(), String> {
    let refuse = |message: &str| Err(message.to_owned());
    if filename.is_empty() {
        return refuse("Output filename must be a non-empty string.");
    }
    if length(filename) > MAX_FILENAME {
        return refuse("Output filename must not exceed 255 characters.");
    }
    if filename.trim() != filename {
        return refuse("Output filename must not have leading or trailing whitespace.");
    }
    if filename == "." || filename == ".." {
        return refuse("Output filename must be a single WAV filename.");
    }
    if filename
        .chars()
        .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return refuse(
            "Output filename must be a single leaf name without path separators, colons, or reserved characters.",
        );
    }
    if filename.ends_with('.') {
        return refuse("Output filename must not end with a trailing dot.");
    }
    let lower = filename.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".wav") else {
        return refuse("Output filename must end with \".wav\".");
    };
    if stem.is_empty() {
        return refuse("Output filename must include a non-empty name before \".wav\".");
    }
    let device = lower.split('.').next().unwrap_or_default().trim_end();
    let numbered = |prefix: &str| {
        device
            .strip_prefix(prefix)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']) || matches!(n, "¹" | "²" | "³"))
    };
    if matches!(device, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt") {
        return Err(format!(
            "Output filename \"{filename}\" uses a reserved Windows device name."
        ));
    }
    Ok(())
}

/// Electron's write result.
pub fn written(receipt: Value, changed: bool, warnings: &[String]) -> Value {
    json!({
        "receipt": receipt,
        "changed": changed,
        "runtimeOutcomes": [],
        "warnings": warnings,
    })
}

/// An edited copy of the project. Publishing it makes one history step.
pub struct Applied {
    pub document: ProjectDocument,
    /// In the order applied. Empty when nothing changed.
    pub inverse: Vec<UndoRecord>,
    pub kinds: Vec<ChangeKind>,
    pub label: &'static str,
    /// Only text that no pass plays changed.
    pub silent: bool,
}

impl Applied {
    fn submit(&mut self, operation: ProjectOperation) -> Result<Option<ChangeKind>, Failure> {
        let change = self.document.submit(operation).map_err(refused)?;
        Ok(change.map(|change| {
            self.kinds.push(change.kind.clone());
            self.inverse.push(change.inverse);
            change.kind
        }))
    }

    fn arrange(&mut self, op: ArrangementEdit) -> Result<Option<ChangeKind>, Failure> {
        let patch = self.document.arrangement_patch(op);
        self.submit(ProjectOperation::Arrangement(patch))
    }

    fn property(&mut self, target: &str, op: ObjectPropertyEdit) -> Result<(), Failure> {
        let patch = self.document.object_properties_patch(target.into(), op);
        self.submit(ProjectOperation::ObjectProperties(patch))?;
        Ok(())
    }

    fn clip(&mut self, target: &str, op: AudioClipEdit) -> Result<(), Failure> {
        let patch = self.document.audio_clip_patch(target.into(), op);
        self.submit(ProjectOperation::AudioClip(patch))?;
        Ok(())
    }

    fn text(&mut self, target: Option<String>, edit: ProjectEdit) -> Result<(), Failure> {
        let patch = self.document.patch(target, edit);
        self.submit(ProjectOperation::Text(patch))?;
        Ok(())
    }
}

fn refused(error: EditError) -> Failure {
    let code = match error {
        EditError::UnsupportedObjectProperties => "UNSUPPORTED_CONTENT",
        _ => "INVALID_INPUT",
    };
    Failure::new(code, error.to_string())
}

fn invalid(message: impl Into<String>) -> Failure {
    Failure::new("INVALID_INPUT", message)
}

/// Apply one tool's edit to a copy, so that a refusal changes nothing.
pub fn apply(document: &ProjectDocument, edit: &Edit) -> Result<Applied, Failure> {
    let mut applied = Applied {
        document: document.clone(),
        inverse: Vec::new(),
        kinds: Vec::new(),
        silent: false,
        label: match edit {
            Edit::Code { .. } | Edit::Instrument { .. } => "MCP: Update Instrument",
            Edit::ScoreObject { .. } => "MCP: Update Score Object",
            Edit::Properties(_) => "MCP: Set Project Properties",
        },
    };
    match edit {
        Edit::Code {
            instrument_id,
            changes,
        } => code(&mut applied, instrument_id, changes)?,
        Edit::Instrument {
            instrument_id,
            changes,
        } => instrument(&mut applied, instrument_id, changes)?,
        Edit::ScoreObject { locator, changes } => score_object(&mut applied, locator, changes)?,
        Edit::Properties(changes) => properties(&mut applied, changes)?,
    }
    applied.document.publish_as_one(document.revision());
    Ok(applied)
}

fn code(applied: &mut Applied, id: &str, changes: &CodeChanges) -> Result<(), Failure> {
    let found = applied
        .document
        .instrument_targets()
        .into_iter()
        .find(|item| item.arrangement_id == id)
        .ok_or_else(|| {
            Failure::new(
                "NOT_FOUND",
                format!("Instrument \"{id}\" was not found in the Arrangement."),
            )
        })?;
    let kind = found.kind.rsplit('.').next().unwrap_or("Unknown");
    let body = match kind {
        "GenericInstrument" => {
            if changes.instrument_text.is_some() || changes.always_on_instrument_text.is_some() {
                return Err(invalid(
                    "GenericInstrument supports text, globalOrc, and globalSco, not BlueSynthBuilder fields.",
                ));
            }
            &changes.text
        }
        "BlueSynthBuilder" => {
            if changes.text.is_some() {
                return Err(invalid(
                    "BlueSynthBuilder supports instrumentText, alwaysOnInstrumentText, globalOrc, and globalSco, not text.",
                ));
            }
            &changes.instrument_text
        }
        _ => {
            return Err(Failure::new(
                "UNSUPPORTED_CONTENT",
                format!("Instrument \"{id}\" of type {kind} does not support MCP code editing."),
            ));
        }
    };
    let text = body.clone().or(found.text).unwrap_or_default();
    applied.text(
        None,
        ProjectEdit {
            title: None,
            score_text: None,
            instrument: Some(InstrumentEdit {
                target: found.id,
                text,
                comment: None,
                global_orc: changes.global_orc.clone(),
                global_sco: changes.global_sco.clone(),
                always_on: changes.always_on_instrument_text.clone(),
            }),
        },
    )
}

fn instrument(applied: &mut Applied, id: &str, changes: &InstrumentChanges) -> Result<(), Failure> {
    let existing = applied
        .document
        .instrument_targets()
        .into_iter()
        .find(|item| item.arrangement_id == id);
    let (target, name, enabled) = match existing {
        Some(found) => (found.id, Some(found.name), found.enabled),
        None => {
            if changes.name.is_none() {
                return Err(invalid(
                    "Creating a new instrument requires a non-empty name.",
                ));
            }
            applied.label = "MCP: Add Instrument";
            let Some(ChangeKind::Arrangement(added)) = applied.arrange(ArrangementEdit::Add {})?
            else {
                return Err(invalid("Could not add an instrument."));
            };
            let target = added.target;
            applied.arrange(ArrangementEdit::Renumber {
                target: target.clone(),
                id: id.into(),
            })?;
            (target, None, true)
        }
    };
    // A new name alone for an instrument makes no sound.
    applied.silent = name.is_some() && changes.enabled.is_none_or(|new| new == enabled);
    if let Some(new) = &changes.name
        && name.as_ref() != Some(new)
    {
        applied.arrange(ArrangementEdit::Rename {
            target: target.clone(),
            name: new.clone(),
        })?;
    }
    if let Some(new) = changes.enabled
        && new != enabled
    {
        applied.arrange(ArrangementEdit::SetEnabled {
            target,
            enabled: new,
        })?;
    }
    Ok(())
}

fn score_object(
    applied: &mut Applied,
    locator: &ScoreLocator,
    changes: &ObjectChanges,
) -> Result<(), Failure> {
    let missing = || {
        Failure::new(
            "NOT_FOUND",
            "The specified score layer or object was not found for the current project receipt.",
        )
    };
    let index = locator.object_index;
    // A pattern row holds no score objects that can be changed.
    if applied
        .document
        .score_timeline()
        .get(*locator.layer_group_path.first().ok_or_else(missing)?)
        .is_some_and(|group| group.kind == "patterns")
    {
        return Err(missing());
    }
    let entry = applied
        .document
        .score_layer_entries(
            &locator.layer_group_path,
            locator.layer_index,
            MAX_SCORE_LAYER_OBJECTS,
        )
        .map_err(|error| match error {
            ScoreLayerInspectionError::MissingLayer => missing(),
            _ => Failure::new("UNSUPPORTED_CONTENT", "Score layer timing is unavailable."),
        })?
        .iter()
        .find(|entry| entry.object_index == index)
        .map(|entry| {
            let kind = entry.kind.rsplit('.').next().unwrap_or("Unknown");
            (kind.to_owned(), entry.name.to_owned(), entry.start_beat)
        });
    let (kind, current_name, current_start) = entry.ok_or_else(|| {
        Failure::new(
            "NOT_FOUND",
            format!("Score object at index {index} was not found on the specified layer."),
        )
    })?;
    let target = applied
        .document
        .score_layer_target(&locator.layer_group_path, locator.layer_index, index)
        .ok_or_else(missing)?;
    if changes.text.is_some() && kind != "GenericScore" {
        return Err(Failure::new(
            "UNSUPPORTED_CONTENT",
            format!("Score object of type {kind} does not support MCP text updates."),
        ));
    }
    match target {
        ScoreEntryTarget::Clip {
            target,
            start_beat,
            name,
        } => {
            if let Some(new) = &changes.name
                && *new != name
            {
                applied.clip(&target, AudioClipEdit::Rename { name: new.clone() })?;
            }
            if let Some(start_beat) = changes.start {
                applied.clip(&target, AudioClipEdit::Move { start_beat })?;
            }
            if let Some(duration) = changes.duration {
                let start = changes.start.or(start_beat).ok_or_else(|| {
                    Failure::new("UNSUPPORTED_CONTENT", "Score layer timing is unavailable.")
                })?;
                applied.clip(
                    &target,
                    AudioClipEdit::TrimRight {
                        end_beat: start + duration,
                    },
                )?;
            }
        }
        ScoreEntryTarget::Object {
            target,
            text_target,
            layer,
        } => {
            let properties = applied.document.object_properties(&target);
            // What has no properties, such as an Instance, still moves as
            // a drag in the window moves it.
            if matches!(properties, Err(EditError::UnsupportedObjectProperties))
                && changes.name.is_none()
                && changes.duration.is_none()
                && let Some(start) = changes.start
            {
                let moves = vec![SelectionMove { target, layer }];
                let patch = applied.document.selection_patch(SelectionEdit::Move {
                    moves,
                    delta: start - current_start,
                });
                applied.submit(ProjectOperation::Selection(patch))?;
                return Ok(());
            }
            if let Some(name) = &changes.name
                && *name != current_name
            {
                applied.property(&target, ObjectPropertyEdit::Rename { name: name.clone() })?;
            }
            // Each keeps the object's own time base.
            if let Some(beats) = changes.start {
                let time_base = applied
                    .document
                    .object_properties(&target)
                    .map_err(refused)?
                    .start
                    .time_base;
                applied.property(&target, ObjectPropertyEdit::SetStart { beats, time_base })?;
            }
            if let Some(beats) = changes.duration {
                let time_base = applied
                    .document
                    .object_properties(&target)
                    .map_err(refused)?
                    .duration
                    .time_base;
                applied.property(
                    &target,
                    ObjectPropertyEdit::SetDuration { beats, time_base },
                )?;
            }
            if let Some(text) = &changes.text {
                let edit = ProjectEdit {
                    title: None,
                    score_text: Some(text.clone()),
                    instrument: None,
                };
                applied.text(text_target, edit)?;
            }
        }
    }
    Ok(())
}

fn properties(applied: &mut Applied, changes: &PropertyChanges) -> Result<(), Failure> {
    let current = applied.document.project_properties().map_err(refused)?;
    if changes.ksmps.is_some() || changes.nchnls.is_some() {
        // A stored value is read as Electron reads it, and must be a count.
        let count = |new: Option<u64>, stored: &str| {
            new.or_else(|| {
                let number: f64 = match stored.trim() {
                    "" => 0.,
                    text => text.parse().ok()?,
                };
                (number.fract() == 0. && number >= 1. && number <= MAX_SAFE_INTEGER as f64)
                    .then_some(number as u64)
            })
        };
        let channels = if current.channels.is_empty() {
            "2"
        } else {
            &current.channels
        };
        let Some(width) = count(changes.nchnls, channels).filter(|n| *n <= MAX_CHANNELS) else {
            return Err(invalid(format!(
                "nchnls must be between 1 and {MAX_CHANNELS}."
            )));
        };
        let frames = count(changes.ksmps, &current.ksmps);
        if frames.is_none_or(|frames| width.saturating_mul(frames) > MAX_KSMPS) {
            return Err(invalid("ksmps × nchnls must fit the Csound output buffer."));
        }
    }
    let text = |new: &Option<String>, old: &str| new.clone().filter(|new| new != old);
    let number = |new: Option<u64>, old: &str| new.map(|n| n.to_string()).filter(|new| new != old);
    let edit = ProjectPropertiesEdit {
        title: text(&changes.title, &current.title),
        author: text(&changes.author, &current.author),
        notes: text(&changes.notes, &current.notes),
        sample_rate: number(changes.sample_rate, &current.sample_rate),
        ksmps: number(changes.ksmps, &current.ksmps),
        channels: number(changes.nchnls, &current.channels),
        ..Default::default()
    };
    if edit != ProjectPropertiesEdit::default() {
        applied.silent =
            edit.sample_rate.is_none() && edit.ksmps.is_none() && edit.channels.is_none();
        let patch = applied.document.project_properties_patch(edit);
        applied.submit(ProjectOperation::ProjectProperties(patch))?;
    }
    Ok(())
}
