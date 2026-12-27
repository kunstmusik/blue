//! Revision-bound Blue Live edits. The inverse owns only the displaced
//! fields, cells or grid band. Saved sets keep their authored references.
use super::{LiveData, LiveObject, LiveSet, MAX_SAFE_INTEGER};
use crate::project::{
    ChangeKind, ClipSoundType, EditError, ProjectDocument, ScoreClipboard,
    editing::identity::IdentityIndex,
    operation::{named, named_patch},
    score::Object,
    xml::{MAX_NODES, valid_text},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, mem};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct BlueLiveSlot {
    pub column: usize,
    pub row: usize,
}

impl<'de> Deserialize<'de> for BlueLiveSlot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            column: usize,
            row: usize,
        }
        let Fields { column, row } = named(d)?;
        Ok(Self { column, row })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveCell {
    pub slot: BlueLiveSlot,
    pub id: String,
    pub enabled: bool,
    pub name: String,
    pub kind: String,
    pub score_text: Option<String>,
    pub script_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BlueLiveSet {
    pub name: String,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveSnapshot {
    pub document: String,
    pub revision: u32,
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<BlueLiveCell>,
    pub sets: Vec<BlueLiveSet>,
    pub tempo: i64,
    pub repeat: i64,
    pub repeat_enabled: bool,
    pub live_code_text: String,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlueLiveSoundType {
    External,
    GenericScore,
    JMask,
    Machine,
    PatternObject,
    PianoRoll,
    PythonObject,
    JavaScriptObject,
    TrackerObject,
}

impl BlueLiveSoundType {
    pub const ALL: [Self; 9] = [
        Self::External,
        Self::GenericScore,
        Self::JMask,
        Self::Machine,
        Self::PatternObject,
        Self::PianoRoll,
        Self::PythonObject,
        Self::JavaScriptObject,
        Self::TrackerObject,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::External => "External",
            Self::GenericScore => "GenericScore",
            Self::JMask => "JMask",
            Self::Machine => "Machine",
            Self::PatternObject => "PatternObject",
            Self::PianoRoll => "PianoRoll",
            Self::PythonObject => "PythonObject",
            Self::JavaScriptObject => "JavaScriptObject",
            Self::TrackerObject => "TrackerObject",
        }
    }

    pub fn from_kind(kind: &str) -> Option<Self> {
        let name = kind.strip_prefix("blue.soundObject.").unwrap_or(kind);
        Self::ALL.into_iter().find(|kind| kind.label() == name)
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BlueLiveEdit {
    Create {
        slot: BlueLiveSlot,
    },
    CreateSoundObject {
        slot: BlueLiveSlot,
        #[serde(rename = "objectType")]
        object_type: BlueLiveSoundType,
        #[serde(rename = "expectedId")]
        expected_id: Option<String>,
    },
    ReplaceFromXml {
        slot: BlueLiveSlot,
        xml: String,
        #[serde(rename = "expectedId")]
        expected_id: Option<String>,
    },
    Rename {
        id: String,
        name: String,
    },
    Cut {
        id: String,
    },
    SetEnabled {
        id: String,
        enabled: bool,
    },
    SetScoreText {
        id: String,
        text: String,
    },
    SetScriptText {
        id: String,
        text: String,
    },
    Clear {
        id: String,
    },
    Move {
        id: String,
        slot: BlueLiveSlot,
    },
    Copy {
        id: String,
        slot: BlueLiveSlot,
    },
    Paste {
        xml: String,
        slot: BlueLiveSlot,
    },
    InsertRow {
        index: usize,
    },
    RemoveRow {
        index: usize,
    },
    InsertColumn {
        index: usize,
    },
    RemoveColumn {
        index: usize,
    },
    SetTempo {
        tempo: i64,
    },
    SetRepeat {
        repeat: i64,
    },
    SetRepeatEnabled {
        enabled: bool,
    },
    SetLiveCode {
        text: String,
    },
    SaveSet {
        name: String,
    },
    ApplySet {
        index: usize,
    },
    RemoveSet {
        index: usize,
    },
    MoveSet {
        from: usize,
        to: usize,
    },
}

impl BlueLiveEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Create { .. } | Self::CreateSoundObject { .. } => "Add Live SoundObject",
            Self::ReplaceFromXml { .. } => "Paste Live SoundObject",
            Self::Rename { .. } => "Rename Live SoundObject",
            Self::Cut { .. } => "Cut Live SoundObject",
            Self::SetEnabled { .. } => "Change Live Cell Enablement",
            Self::SetScoreText { .. } => "Edit Live Score",
            Self::SetScriptText { .. } => "Edit Live Script",
            Self::Clear { .. } => "Remove Live SoundObject",
            Self::Move { .. } => "Move Live SoundObject",
            Self::Paste { .. } => "Paste Live SoundObject",
            Self::Copy { .. } => "Copy Live SoundObject",
            Self::InsertRow { .. } => "Insert Live Row",
            Self::RemoveRow { .. } => "Remove Live Row",
            Self::InsertColumn { .. } => "Insert Live Column",
            Self::RemoveColumn { .. } => "Remove Live Column",
            Self::SetTempo { .. } => "Change Live Tempo",
            Self::SetRepeat { .. } => "Change Live Repeat Interval",
            Self::SetRepeatEnabled { .. } => "Change Live Repeat",
            Self::SetLiveCode { .. } => "Edit Live Code",
            Self::SaveSet { .. } => "Save Live Set",
            Self::ApplySet { .. } => "Apply Live Set",
            Self::RemoveSet { .. } => "Remove Live Set",
            Self::MoveSet { .. } => "Move Live Set",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BlueLivePatch {
    pub document: String,
    pub revision: u32,
    pub edit: BlueLiveEdit,
}

named_patch! { BlueLivePatch {
    #[serde(deserialize_with = "named")]
    edit: BlueLiveEdit,
} }

type Cell = Option<LiveObject>;

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct BlueLiveAction(Action);

impl BlueLiveAction {
    pub(in crate::project) fn is_preference(&self) -> bool {
        matches!(
            self.0,
            Action::RepeatEnabled(_) | Action::Edit(BlueLiveEdit::SetRepeatEnabled { .. })
        )
    }
}

#[derive(Retained, Clone, Debug)]
enum Action {
    Edit(BlueLiveEdit),
    Cell(BlueLiveSlot, Box<Cell>),
    Move(BlueLiveSlot, BlueLiveSlot),
    Enabled(Vec<(BlueLiveSlot, bool)>),
    ScoreText(BlueLiveSlot, String),
    ScriptText(BlueLiveSlot, String),
    Name(BlueLiveSlot, String),
    Row(usize, Option<Vec<Cell>>),
    Column(usize, Option<Vec<Cell>>),
    Tempo(i64),
    Repeat(i64),
    RepeatEnabled(bool),
    LiveCode(String),
    Set(usize, Option<LiveSet>),
    MoveSet(usize, usize),
}

impl BlueLiveAction {
    pub(in crate::project) fn new(edit: BlueLiveEdit) -> Self {
        Self(Action::Edit(edit))
    }
}

impl ProjectDocument {
    pub fn blue_live(&self) -> Result<BlueLiveSnapshot, EditError> {
        let live = &self.project().ok_or(EditError::NoProject)?.live;
        let (columns, rows) = live.size();
        Ok(BlueLiveSnapshot {
            document: self.document.clone(),
            revision: self.revision,
            columns,
            rows,
            cells: live
                .objects()
                .map(|(slot, cell)| BlueLiveCell {
                    slot,
                    id: cell.id.clone(),
                    enabled: cell.enabled,
                    name: cell
                        .sound
                        .as_ref()
                        .map_or("", |sound| sound.clip_metadata().0)
                        .into(),
                    kind: cell.sound.as_ref().map_or("", |sound| sound.kind()).into(),
                    score_text: cell
                        .sound
                        .as_ref()
                        .and_then(|sound| sound.clip_score_text())
                        .map(str::to_owned),
                    script_text: cell
                        .sound
                        .as_ref()
                        .and_then(|sound| sound.live_script_text())
                        .map(str::to_owned),
                })
                .collect(),
            sets: live
                .sets
                .iter()
                .map(|set| BlueLiveSet {
                    name: set.name.clone(),
                    ids: set.ids.clone(),
                })
                .collect(),
            tempo: live.tempo,
            repeat: live.repeat,
            repeat_enabled: live.repeat_enabled,
            live_code_text: live.live_code_text.clone(),
        })
    }

    /// Read a detached cell object for another authoring surface. The live
    /// wrapper's enablement, trigger keys and runtime identity never travel.
    pub fn blue_live_object_xml(&self, id: &str) -> Result<String, EditError> {
        self.blue_live_sound(id)?.blue_live_resource_xml()
    }

    pub fn copy_blue_live_selection(&self, id: &str) -> Result<ScoreClipboard, EditError> {
        // Live cells load in their own time context. Resolve authored seconds
        // and meter-based lengths in this Score before normalizing to beats.
        let node = crate::project::xml::Element::parse(&self.blue_live_object_xml(id)?)
            .map_err(|_| EditError::InvalidSoundObjectXml)?;
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        ScoreClipboard::from_live_object(&score.clipboard_sound(node)?)
    }

    pub fn validate_blue_live_clipboard(&self, xml: &str) -> Result<(), EditError> {
        decode_live_clipboard(xml).map(drop)
    }

    fn blue_live_sound(&self, id: &str) -> Result<&Object, EditError> {
        self.project()
            .ok_or(EditError::NoProject)?
            .live
            .locate(id)?
            .1
            .sound
            .as_deref()
            .ok_or(EditError::UnsupportedBlueLiveObject)
    }

    pub fn copy_blue_live_score(&self, id: &str) -> Result<String, EditError> {
        let (_, source) = self
            .project()
            .ok_or(EditError::NoProject)?
            .live
            .locate(id)?;
        let sound = source
            .sound
            .as_ref()
            .and_then(|s| s.copy_live_generic())
            .ok_or(EditError::UnsupportedBlueLiveObject)?;
        let mut writer = crate::project::xml::Writer::default();
        sound.write_live(&mut writer);
        Ok(writer.finish())
    }

    pub fn blue_live_patch(&self, edit: BlueLiveEdit) -> BlueLivePatch {
        BlueLivePatch {
            document: self.document.clone(),
            revision: self.revision,
            edit,
        }
    }

    pub(in crate::project) fn swap_blue_live(
        &mut self,
        action: &mut BlueLiveAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let live = &mut self.current.as_mut().ok_or(EditError::NoProject)?.live;
        if let Action::Edit(edit) = &action.0 {
            let Some(prepared) = live.prepare(edit, &self.identities)? else {
                return Ok(None);
            };
            action.0 = prepared;
        }
        live.swap(&mut action.0);
        Ok(Some(ChangeKind::BlueLive))
    }
}

impl LiveData {
    fn size(&self) -> (usize, usize) {
        (self.bins.len(), self.bins[0].len())
    }

    pub(super) fn objects(&self) -> impl Iterator<Item = (BlueLiveSlot, &LiveObject)> {
        self.bins.iter().enumerate().flat_map(|(column, cells)| {
            cells.iter().enumerate().filter_map(move |(row, cell)| {
                cell.as_ref()
                    .map(|cell| (BlueLiveSlot { column, row }, cell))
            })
        })
    }

    fn locate(&self, id: &str) -> Result<(BlueLiveSlot, &LiveObject), EditError> {
        self.objects()
            .find(|(_, object)| object.id == id)
            .ok_or(EditError::MissingBlueLiveObject)
    }

    fn verify_empty(&self, slot: BlueLiveSlot) -> Result<(), EditError> {
        self.verify_target(slot, None)
    }

    pub(super) fn verify_target(
        &self,
        slot: BlueLiveSlot,
        expected: Option<&str>,
    ) -> Result<(), EditError> {
        let cell = self
            .bins
            .get(slot.column)
            .and_then(|column| column.get(slot.row))
            .ok_or(EditError::InvalidBlueLiveEdit)?;
        match (cell.as_ref(), expected) {
            (None, None) => Ok(()),
            (Some(cell), Some(expected)) if cell.id == expected => Ok(()),
            (Some(_), None) => Err(EditError::OccupiedBlueLiveSlot),
            _ => Err(EditError::MissingBlueLiveObject),
        }
    }

    fn prepare(
        &self,
        edit: &BlueLiveEdit,
        ids: &IdentityIndex,
    ) -> Result<Option<Action>, EditError> {
        use BlueLiveEdit::*;
        let (columns, rows) = self.size();
        let prepared = match edit {
            Create { slot } => {
                self.verify_empty(*slot)?;
                new_cell(*slot, Object::new_clip(ClipSoundType::GenericScore), ids)?
            }
            CreateSoundObject {
                slot,
                object_type,
                expected_id,
            } => {
                self.verify_target(*slot, expected_id.as_deref())?;
                new_cell(*slot, Object::new_live(*object_type), ids)?
            }
            ReplaceFromXml {
                slot,
                xml,
                expected_id,
            } => {
                self.verify_target(*slot, expected_id.as_deref())?;
                new_cell(*slot, decode_live_clipboard(xml)?, ids)?
            }
            Rename { id, name } => {
                let (slot, cell) = self.locate(id)?;
                let sound = cell
                    .sound
                    .as_deref()
                    .ok_or(EditError::UnsupportedBlueLiveObject)?;
                if name == sound.clip_metadata().0 {
                    return Ok(None);
                }
                check_text(name)?;
                Action::Name(slot, name.clone())
            }
            SetEnabled { id, enabled } => {
                let (slot, object) = self.locate(id)?;
                if object.enabled == *enabled {
                    return Ok(None);
                }
                Action::Enabled(vec![(slot, *enabled)])
            }
            SetScoreText { id, text } => {
                let (slot, object) = self.locate(id)?;
                let old = object
                    .sound
                    .as_ref()
                    .and_then(|sound| sound.clip_score_text())
                    .ok_or(EditError::UnsupportedBlueLiveObject)?;
                if old == text {
                    return Ok(None);
                }
                check_text(text)?;
                Action::ScoreText(slot, text.clone())
            }
            SetScriptText { id, text } => {
                let (slot, object) = self.locate(id)?;
                let old = object
                    .sound
                    .as_ref()
                    .and_then(|sound| sound.live_script_text())
                    .ok_or(EditError::UnsupportedBlueLiveObject)?;
                if old == text {
                    return Ok(None);
                }
                check_text(text)?;
                Action::ScriptText(slot, text.clone())
            }
            Clear { id } | Cut { id } => Action::Cell(self.locate(id)?.0, Box::new(None)),
            Move { id, slot } => {
                let (from, _) = self.locate(id)?;
                if from == *slot {
                    return Ok(None);
                }
                self.verify_empty(*slot)?;
                Action::Move(from, *slot)
            }
            Paste { xml, slot } => {
                self.verify_empty(*slot)?;
                new_cell(*slot, decode_live_clipboard(xml)?, ids)?
            }
            Copy { id, slot } => {
                self.verify_empty(*slot)?;
                let (_, source) = self.locate(id)?;
                let sound = source
                    .sound
                    .as_deref()
                    .ok_or(EditError::UnsupportedBlueLiveObject)?;
                new_cell(*slot, sound.copy_for_blue_live()?, ids)?
            }
            InsertRow { index } if *index <= rows => {
                check_size(columns, rows + 1)?;
                Action::Row(*index, Some(vec![None; columns]))
            }
            RemoveRow { index } if rows > 1 && *index < rows => Action::Row(*index, None),
            InsertColumn { index } if *index <= columns => {
                check_size(columns + 1, rows)?;
                Action::Column(*index, Some(vec![None; rows]))
            }
            RemoveColumn { index } if columns > 1 && *index < columns => {
                Action::Column(*index, None)
            }
            SetTempo { tempo } if valid_interval(*tempo) => {
                if *tempo == self.tempo {
                    return Ok(None);
                }
                Action::Tempo(*tempo)
            }
            SetRepeat { repeat } if valid_interval(*repeat) => {
                if *repeat == self.repeat {
                    return Ok(None);
                }
                Action::Repeat(*repeat)
            }
            SetRepeatEnabled { enabled } => {
                if *enabled == self.repeat_enabled {
                    return Ok(None);
                }
                Action::RepeatEnabled(*enabled)
            }
            SetLiveCode { text } => {
                if *text == self.live_code_text {
                    return Ok(None);
                }
                check_text(text)?;
                Action::LiveCode(text.clone())
            }
            SaveSet { name } if !name.trim().is_empty() => {
                check_text(name)?;
                let ids = self
                    .objects()
                    .filter(|(_, cell)| cell.enabled)
                    .map(|(_, cell)| cell.id.clone())
                    .collect();
                Action::Set(
                    self.sets.len(),
                    Some(LiveSet {
                        name: name.clone(),
                        ids,
                    }),
                )
            }
            ApplySet { index } => {
                let set = self
                    .sets
                    .get(*index)
                    .ok_or(EditError::InvalidBlueLiveEdit)?;
                let selected: HashSet<_> = set.ids.iter().map(String::as_str).collect();
                let changed: Vec<_> = self
                    .objects()
                    .filter_map(|(slot, object)| {
                        let enabled = selected.contains(object.id.as_str());
                        (enabled != object.enabled).then_some((slot, enabled))
                    })
                    .collect();
                if changed.is_empty() {
                    return Ok(None);
                }
                Action::Enabled(changed)
            }
            RemoveSet { index } if *index < self.sets.len() => Action::Set(*index, None),
            MoveSet { from, to } if *from < self.sets.len() && *to < self.sets.len() => {
                if from == to {
                    return Ok(None);
                }
                Action::MoveSet(*from, *to)
            }
            _ => return Err(EditError::InvalidBlueLiveEdit),
        };
        Ok(Some(prepared))
    }

    fn swap(&mut self, action: &mut Action) {
        match action {
            Action::Edit(_) => unreachable!("only prepared Live operations enter history"),
            Action::Cell(slot, value) => {
                mem::swap(&mut self.bins[slot.column][slot.row], value.as_mut())
            }
            Action::Move(from, to) => {
                let first = self.bins[from.column][from.row].take();
                let other = mem::replace(&mut self.bins[to.column][to.row], first);
                self.bins[from.column][from.row] = other;
            }
            Action::Enabled(values) => {
                for (slot, enabled) in values {
                    let object = self.bins[slot.column][slot.row]
                        .as_mut()
                        .expect("history owns this cell");
                    mem::swap(&mut object.enabled, enabled);
                }
            }
            Action::ScoreText(slot, value) => {
                let text = self.bins[slot.column][slot.row]
                    .as_mut()
                    .and_then(|object| object.sound.as_mut())
                    .and_then(|sound| sound.clip_score_text_mut())
                    .expect("history owns this GenericScore");
                mem::swap(text, value);
            }
            Action::ScriptText(slot, value) => {
                let text = self.bins[slot.column][slot.row]
                    .as_mut()
                    .and_then(|object| object.sound.as_mut())
                    .and_then(|sound| sound.live_script_text_mut())
                    .expect("history owns this Live script");
                mem::swap(text, value);
            }
            Action::Name(slot, value) => {
                let sound = self.bins[slot.column][slot.row]
                    .as_mut()
                    .and_then(|cell| cell.sound.as_mut())
                    .expect("history owns this Live object");
                *value = sound.swap_clip_name(mem::take(value));
            }
            Action::Row(index, band) => {
                if let Some(cells) = band.take() {
                    for (column, cell) in self.bins.iter_mut().zip(cells) {
                        column.insert(*index, cell);
                    }
                } else {
                    *band = Some(
                        self.bins
                            .iter_mut()
                            .map(|column| column.remove(*index))
                            .collect(),
                    );
                }
            }
            Action::Column(index, band) => swap_vec(&mut self.bins, *index, band),
            Action::Tempo(tempo) => mem::swap(&mut self.tempo, tempo),
            Action::Repeat(repeat) => mem::swap(&mut self.repeat, repeat),
            Action::RepeatEnabled(enabled) => mem::swap(&mut self.repeat_enabled, enabled),
            Action::LiveCode(text) => mem::swap(&mut self.live_code_text, text),
            Action::Set(index, set) => swap_vec(&mut self.sets, *index, set),
            Action::MoveSet(from, to) => {
                let set = self.sets.remove(*from);
                self.sets.insert(*to, set);
                mem::swap(from, to);
            }
        }
    }
}

fn decode_live_clipboard(xml: &str) -> Result<Object, EditError> {
    let invalid = EditError::InvalidBlueLiveEdit;
    let node = crate::project::xml::Element::parse(xml).map_err(|_| invalid)?;
    if node.name != "soundObject" {
        return Err(invalid);
    }
    let mut warnings = Vec::new();
    let sound = Object::read_live(&node, &mut warnings).map_err(|_| invalid)?;
    if !warnings.is_empty() {
        return Err(invalid);
    }
    sound.copy_for_blue_live()
}

fn new_cell(slot: BlueLiveSlot, sound: Object, ids: &IdentityIndex) -> Result<Action, EditError> {
    Ok(Action::Cell(
        slot,
        Box::new(Some(LiveObject {
            id: ids.allocate_live_object()?,
            note_keys: ids.note_allocator().many(sound.direct_roll_note_count())?,
            key: -1,
            midi: -1,
            enabled: false,
            sound: Some(Box::new(sound)),
        })),
    ))
}

fn valid_interval(value: i64) -> bool {
    (1..=MAX_SAFE_INTEGER).contains(&value)
}

fn check_text(value: &str) -> Result<(), EditError> {
    if valid_text(value) {
        Ok(())
    } else {
        Err(EditError::InvalidProjectText)
    }
}

fn check_size(columns: usize, rows: usize) -> Result<(), EditError> {
    if columns.saturating_mul(rows).saturating_add(columns) < MAX_NODES as usize {
        Ok(())
    } else {
        Err(EditError::BlueLiveGridLimit)
    }
}

fn swap_vec<T>(values: &mut Vec<T>, index: usize, other: &mut Option<T>) {
    if let Some(value) = other.take() {
        values.insert(index, value);
    } else {
        *other = Some(values.remove(index));
    }
}
