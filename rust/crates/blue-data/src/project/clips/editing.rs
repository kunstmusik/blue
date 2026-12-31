//! Revisioned authoring for dormant Clips data. A bin is addressed by its
//! scene and authored Score Track identities, independent of display order.

mod piano_roll;
pub use piano_roll::ClipsPianoRollPatch;

use super::{Cell, Clip, Clips, Item, Scene};
use crate::project::{
    BlueData, ChangeKind, EditError, ProjectDocument, ScoreClipboard,
    editing::identity::{IdentityIndex, allocate_id},
    format::is_ecmascript_whitespace,
    operation::{named, named_patch},
    score::Object,
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

const MAX_GRID_SLOTS: usize = 65_536;
const MAX_SCENES: usize = 1024;
const DEFAULT_SCENE_COLOR: &str = "#404040";

macro_rules! wire_enum {
    ($ty:ident { $default:ident => $default_value:literal, $($name:ident => $value:literal),+ $(,)? }) => {
        #[derive(Retained, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $ty {
            #[default]
            #[serde(rename = $default_value)]
            $default,
            $(#[serde(rename = $value)] $name),+
        }
        impl $ty {
            pub const fn as_str(self) -> &'static str {
                match self {
                    Self::$default => $default_value,
                    $(Self::$name => $value),+
                }
            }
            pub(super) fn read(raw: &str) -> Option<Self> {
                match raw {
                    $default_value => Some(Self::$default),
                    $($value => Some(Self::$name)),+,
                    _ => None,
                }
            }
        }
    };
}

wire_enum! { ClipLaunchQuantization {
    Bar => "1 bar", Half => "1/2", Quarter => "1/4", Eighth => "1/8",
    Sixteenth => "1/16", None => "None",
} }
wire_enum! { ClipLaunchMode {
    TriggerFromStart => "triggerFromStart", LegatoFromClip => "legatoFromClip",
    LegatoFromProject => "legatoFromProject",
} }
wire_enum! { ClipMode { OneShot => "oneShot", Loop => "loop" } }

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipSoundType {
    GenericScore,
    PianoRoll,
    PatternObject,
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsSlot {
    pub scene_id: String,
    pub group_id: String,
    pub track_id: String,
}

impl<'de> Deserialize<'de> for ClipsSlot {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            scene_id: String,
            group_id: String,
            track_id: String,
        }
        let Fields {
            scene_id,
            group_id,
            track_id,
        } = named(deserializer)?;
        Ok(Self {
            scene_id,
            group_id,
            track_id,
        })
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClipsExpected {
    Keep,
    Stop,
    Clip { clip_id: String },
}

impl<'de> Deserialize<'de> for ClipsExpected {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(
            tag = "kind",
            rename_all = "camelCase",
            rename_all_fields = "camelCase",
            deny_unknown_fields
        )]
        enum Fields {
            Keep {},
            Stop {},
            Clip { clip_id: String },
        }
        Ok(match named(deserializer)? {
            Fields::Keep {} => Self::Keep,
            Fields::Stop {} => Self::Stop,
            Fields::Clip { clip_id } => Self::Clip { clip_id },
        })
    }
}

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ClipsEdit {
    CreateScene {},
    UpdateScene {
        scene_id: String,
        name: Option<String>,
        color: Option<String>,
    },
    DuplicateScene {
        scene_id: String,
    },
    MoveScene {
        scene_id: String,
        before_scene_id: Option<String>,
    },
    RemoveScene {
        scene_id: String,
    },
    SetLaunchMode {
        value: ClipLaunchMode,
    },
    SetLaunchQuantization {
        value: ClipLaunchQuantization,
    },
    SetStop {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
    },
    ClearCell {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
    },
    CreateClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
        object_type: ClipSoundType,
    },
    UpdateClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        clip_id: String,
        name: Option<String>,
        color: Option<String>,
        mode: Option<ClipMode>,
    },
    SetClipText {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        clip_id: String,
        text: String,
    },
    DuplicateClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        clip_id: String,
        destination_scene_id: String,
        expected: ClipsExpected,
    },
    /// Put a new AudioClip of one recording in a bin. `path` is the
    /// reference the project stores.
    CreateAudioClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
        name: String,
        path: String,
        channels: u32,
        duration_seconds: f64,
    },
    PasteClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
        xml: String,
        mode: ClipMode,
    },
    PasteLibraryClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
        source: ClipLibrarySource,
    },
    CopyScoreClip {
        #[serde(deserialize_with = "named")]
        slot: ClipsSlot,
        expected: ClipsExpected,
        source: String,
    },
    CopyClip {
        #[serde(deserialize_with = "named")]
        source: ClipsSlot,
        clip_id: String,
        #[serde(deserialize_with = "named")]
        destination: ClipsSlot,
        expected: ClipsExpected,
    },
    MoveClip {
        #[serde(deserialize_with = "named")]
        source: ClipsSlot,
        clip_id: String,
        #[serde(deserialize_with = "named")]
        destination: ClipsSlot,
        expected: ClipsExpected,
    },
}

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ClipLibrarySource {
    Xml { xml: String },
    ProjectDefinition { definition_id: String, linked: bool },
}

impl ClipsEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::CreateScene {} => "Create scene",
            Self::UpdateScene { .. } => "Edit scene",
            Self::DuplicateScene { .. } => "Duplicate scene",
            Self::MoveScene { .. } => "Move scene",
            Self::RemoveScene { .. } => "Remove scene",
            Self::SetLaunchMode { .. } => "Change clip launch mode",
            Self::SetLaunchQuantization { .. } => "Change clip launch quantization",
            Self::SetStop { .. } => "Set stop marker",
            Self::ClearCell { .. } => "Clear clip bin",
            Self::CreateClip { .. } => "Create clip",
            Self::UpdateClip { .. } => "Edit clip",
            Self::SetClipText { .. } => "Edit clip score",
            Self::DuplicateClip { .. } => "Duplicate clip",
            Self::MoveClip { .. } => "Move clip",
            Self::CopyClip { .. } => "Copy clip",
            Self::CreateAudioClip { .. } => "Add Audio Clip",
            Self::PasteClip { .. } => "Paste clip",
            Self::PasteLibraryClip { .. } => "Paste Library clip",
            Self::CopyScoreClip { .. } => "Copy Score item to Clips",
        }
    }
}

#[derive(Retained, Clone, Debug, Serialize)]
pub struct ClipsPatch {
    pub document: String,
    pub revision: u32,
    pub op: ClipsEdit,
}

named_patch! { ClipsPatch {
    #[serde(deserialize_with = "named")]
    op: ClipsEdit,
} }

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsSnapshot {
    pub document: String,
    pub revision: u32,
    pub launch_quantization: ClipLaunchQuantization,
    pub launch_mode: ClipLaunchMode,
    pub tracks: Vec<ClipsTrack>,
    pub scenes: Vec<ClipsScene>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsTrack {
    pub group_id: String,
    pub track_id: String,
    pub group_name: String,
    pub track_name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsScene {
    pub id: String,
    pub name: String,
    pub color: String,
    pub cells: Vec<ClipsCell>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsCell {
    pub group_id: String,
    pub track_id: String,
    pub content: ClipsCellContent,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClipsCellContent {
    Stop,
    Clip {
        id: String,
        name: String,
        color: String,
        mode: ClipMode,
        object_type: String,
        duration_beats: f64,
    },
}

impl ProjectDocument {
    pub fn clips_snapshot(&self) -> Result<ClipsSnapshot, EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let empty = Clips::default();
        let clips = data.clips.as_ref().unwrap_or(&empty);
        let tracks = data.score.clip_track_labels();
        grid_budget(clips.scenes.len(), tracks.clone().count())?;
        let tracks = tracks
            .map(|(group_id, track_id, group_name, track_name)| ClipsTrack {
                group_id: group_id.into(),
                track_id: track_id.into(),
                group_name: group_name.into(),
                track_name: track_name.into(),
            })
            .collect();
        let scenes = clips
            .scenes
            .iter()
            .map(|scene| {
                let cells = scene
                    .cells
                    .iter()
                    .map(|cell| {
                        let content = match &cell.clip {
                            None => ClipsCellContent::Stop,
                            Some(clip) => {
                                let (kind, duration_beats) = match &clip.item {
                                    Item::Sound(sound) => (
                                        sound.kind().rsplit('.').next().unwrap_or(sound.kind()),
                                        sound.duration(),
                                    ),
                                    Item::Audio(audio) => {
                                        let (_, duration) = audio
                                            .bounds(data.score.time_context())
                                            .map_err(|_| EditError::InvalidClipContent)?;
                                        ("AudioClip", duration)
                                    }
                                };
                                let (name, color) = clip.item.metadata();
                                ClipsCellContent::Clip {
                                    id: clip.id.clone(),
                                    name: name.into(),
                                    color: format!("#{:06x}", color & 0xff_ffff),
                                    mode: clip.mode,
                                    object_type: kind.into(),
                                    duration_beats,
                                }
                            }
                        };
                        Ok(ClipsCell {
                            group_id: cell.group.clone(),
                            track_id: cell.track.clone(),
                            content,
                        })
                    })
                    .collect::<Result<Vec<_>, EditError>>()?;
                Ok(ClipsScene {
                    id: scene.id.clone(),
                    name: scene.name.clone(),
                    color: scene.color.clone(),
                    cells,
                })
            })
            .collect::<Result<Vec<_>, EditError>>()?;
        Ok(ClipsSnapshot {
            document: self.document.clone(),
            revision: self.revision,
            launch_quantization: clips.grid,
            launch_mode: clips.launch,
            tracks,
            scenes,
        })
    }

    pub fn clips_patch(&self, op: ClipsEdit) -> ClipsPatch {
        ClipsPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    pub fn clips_clip_text(&self, slot: &ClipsSlot, id: &str) -> Result<&str, EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let clips = data.clips.as_ref().ok_or(EditError::MissingClipsScene)?;
        let clip = clip_at(clips, &locate(data, clips, slot)?, id)?;
        clip.item.text().ok_or(EditError::InvalidClipContent)
    }

    /// Snapshot the item while the source is still present. A clipboard
    /// carrying project references stays scoped to this document.
    pub fn copy_clip_xml(&self, slot: &ClipsSlot, id: &str) -> Result<String, EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let clips = data.clips.as_ref().ok_or(EditError::MissingClipsScene)?;
        let clip = clip_at(clips, &locate(data, clips, slot)?, id)?;
        Self::snapshot_xml(data, &clip.item)
    }

    /// The standalone XML and Score clipboard of a clip's sound, for pasting
    /// outside Clips. An audio clip has neither.
    pub fn copy_clip_forms(
        &self,
        slot: &ClipsSlot,
        id: &str,
    ) -> Result<(Option<String>, Option<ScoreClipboard>), EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let clips = data.clips.as_ref().ok_or(EditError::MissingClipsScene)?;
        let clip = clip_at(clips, &locate(data, clips, slot)?, id)?;
        Ok(match &clip.item {
            Item::Sound(object) => data.score.clip_copy_forms(object, &self.document),
            Item::Audio(_) => (None, None),
        })
    }

    /// Capture the content at Copy time. Only the same document may paste
    /// this snapshot because library references use project-local IDs.
    pub fn copy_track_item_xml(&self, target: &str) -> Result<String, EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let item =
            data.score
                .copy_root_track_item(&self.identities, &self.document, target, None)?;
        Self::snapshot_xml(data, &item)
    }

    fn snapshot_xml(data: &BlueData, item: &Item) -> Result<String, EditError> {
        let mut writer = crate::project::xml::Writer::default();
        match item {
            Item::Audio(a) => a.write(&mut writer),
            Item::Sound(s) => s.write_live(&mut writer),
        }
        let xml = writer.finish();
        // Do not allow Cut to remove a source that cannot be pasted back.
        normalize_inbound(data, &mut clipboard_item(data, &xml)?)?;
        Ok(xml)
    }

    pub(in crate::project) fn swap_clips(
        &mut self,
        action: &mut ClipsAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let data = self.current.as_mut().ok_or(EditError::NoProject)?;
        let empty = Clips::default();
        let (prepared, check_canonical) = match action {
            ClipsAction::Edit(edit) => {
                let clips = data.clips.as_ref().unwrap_or(&empty);
                let Some(prepared) = prepare(data, clips, &self.identities, &self.document, edit)?
                else {
                    return Ok(None);
                };
                let check_canonical = prepared.checks_canonical_growth(clips);
                (prepared, check_canonical)
            }
            ClipsAction::Restore(saved) => (saved.clone(), false),
        };
        let had_clips = data.clips.is_some();
        let changed_cells = matches!(prepared, Restore::Cells(_));
        let inverse = apply_clips(data, prepared, changed_cells);
        // Structural edits can increase nesting and the combined project
        // node/path count. Roll back before publication if the canonical
        // project cannot be read. Local metadata/text edits stay local.
        if check_canonical && data.checked_save_xml().is_err() {
            apply_clips(data, inverse, changed_cells);
            if !had_clips {
                data.clips = None;
            }
            return Err(EditError::ClipsXmlLimit);
        }
        *action = ClipsAction::Restore(inverse);
        Ok(Some(ChangeKind::Clips))
    }
}

fn apply_clips(data: &mut BlueData, prepared: Restore, changed_cells: bool) -> Restore {
    let clips = data.clips.get_or_insert_with(Clips::default);
    let inverse = prepared.apply(clips);
    if changed_cells {
        clips.order_by_score(&data.score);
    }
    inverse
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ClipsAction {
    Edit(ClipsEdit),
    Restore(Restore),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum Restore {
    Mode(ClipLaunchMode),
    Grid(ClipLaunchQuantization),
    Scene {
        index: usize,
        value: Option<Arc<Scene>>,
    },
    Rows {
        from: usize,
        to: usize,
    },
    SceneFields {
        index: usize,
        name: String,
        color: String,
    },
    Cells(Vec<(CellIndex, Option<Arc<Cell>>)>),
    ClipFields {
        index: CellIndex,
        name: String,
        color: i32,
        mode: ClipMode,
    },
    Text {
        index: CellIndex,
        text: String,
    },
}

#[derive(Retained, Clone, Debug, PartialEq, Eq)]
pub(in crate::project) struct CellIndex {
    scene: usize,
    group: String,
    track: String,
}

impl ClipsAction {
    pub(in crate::project) fn edited_text_id<'a>(&self, clips: &'a Clips) -> Option<&'a str> {
        let Self::Restore(Restore::Text { index, .. }) = self else {
            return None;
        };
        clips.scenes.get(index.scene)?;
        Some(&index.cell(clips)?.clip.as_ref()?.id)
    }
}

impl CellIndex {
    fn position(&self, clips: &Clips) -> Option<usize> {
        clips.scenes[self.scene]
            .cells
            .iter()
            .position(|cell| cell.group == self.group && cell.track == self.track)
    }

    fn cell<'a>(&self, clips: &'a Clips) -> Option<&'a Cell> {
        self.position(clips)
            .map(|i| &clips.scenes[self.scene].cells[i])
    }

    fn clip_mut<'a>(&self, clips: &'a mut Clips) -> &'a mut Clip {
        let pos = self
            .position(clips)
            .expect("clip edit validated its occupied cell");
        clips.scenes[self.scene].cells[pos]
            .clip
            .as_mut()
            .expect("validated clip")
    }

    fn replacement(&self, clip: Option<Clip>) -> Arc<Cell> {
        Arc::new(Cell {
            group: self.group.clone(),
            track: self.track.clone(),
            clip,
        })
    }
}

impl Restore {
    fn checks_canonical_growth(&self, clips: &Clips) -> bool {
        match self {
            Self::Scene { value: Some(_), .. } | Self::Rows { .. } => true,
            Self::Cells(entries) => entries.iter().any(|(_, cell)| cell.is_some()),
            Self::Mode(_) | Self::Grid(_) => {
                clips.scenes.is_empty()
                    && clips.grid == ClipLaunchQuantization::default()
                    && clips.launch == ClipLaunchMode::default()
            }
            _ => false,
        }
    }

    /// Whether this puts back a clip or a stop that a session may not have.
    pub(in crate::project) fn restores_launch(&self) -> bool {
        match self {
            Self::Scene {
                value: Some(scene), ..
            } => !scene.cells.is_empty(),
            Self::Cells(entries) => entries.iter().any(|(_, cell)| cell.is_some()),
            _ => false,
        }
    }

    /// Whether this only takes clips or stops away, which is silent.
    pub(in crate::project) fn only_removes(&self) -> bool {
        match self {
            Self::Scene { value: None, .. } => true,
            Self::Cells(entries) => entries.iter().all(|(_, cell)| cell.is_none()),
            _ => false,
        }
    }

    fn apply(self, clips: &mut Clips) -> Self {
        use std::mem::replace;
        match self {
            Self::Mode(value) => Self::Mode(replace(&mut clips.launch, value)),
            Self::Grid(value) => Self::Grid(replace(&mut clips.grid, value)),
            Self::Scene { index, value } => {
                let value = match value {
                    Some(scene) => {
                        clips.scenes.insert(index, Arc::unwrap_or_clone(scene));
                        None
                    }
                    None => Some(Arc::new(clips.scenes.remove(index))),
                };
                Self::Scene { index, value }
            }
            Self::Rows { from, to } => {
                let scene = clips.scenes.remove(from);
                clips.scenes.insert(to, scene);
                Self::Rows { from: to, to: from }
            }
            Self::SceneFields { index, name, color } => {
                let scene = &mut clips.scenes[index];
                Self::SceneFields {
                    index,
                    name: replace(&mut scene.name, name),
                    color: replace(&mut scene.color, color),
                }
            }
            Self::Cells(entries) => Self::Cells(
                entries
                    .into_iter()
                    .map(|(index, cell)| {
                        let old = index
                            .position(clips)
                            .map(|i| Arc::new(clips.scenes[index.scene].cells.remove(i)));
                        if let Some(cell) = cell {
                            clips.scenes[index.scene]
                                .cells
                                .push(Arc::unwrap_or_clone(cell));
                        }
                        (index, old)
                    })
                    .collect(),
            ),
            Self::ClipFields {
                index,
                name,
                color,
                mode,
            } => {
                let clip = index.clip_mut(clips);
                let old_name = clip.item.swap_name(name);
                let old_color = clip.item.swap_color(color);
                Self::ClipFields {
                    index,
                    name: old_name,
                    color: old_color,
                    mode: replace(&mut clip.mode, mode),
                }
            }
            Self::Text { index, text } => {
                let clip = index.clip_mut(clips);
                let text = replace(clip.item.text_mut().expect("validated clip text"), text);
                Self::Text { index, text }
            }
        }
    }
}

fn prepare(
    data: &BlueData,
    clips: &Clips,
    identities: &IdentityIndex,
    document: &str,
    edit: &ClipsEdit,
) -> Result<Option<Restore>, EditError> {
    let result = match edit {
        ClipsEdit::SetLaunchMode { value } => {
            (*value != clips.launch).then_some(Restore::Mode(*value))
        }
        ClipsEdit::SetLaunchQuantization { value } => {
            (*value != clips.grid).then_some(Restore::Grid(*value))
        }
        ClipsEdit::CreateScene {} => {
            grid_budget(clips.scenes.len() + 1, data.score.track_addresses().count())?;
            let names: HashSet<_> = clips
                .scenes
                .iter()
                .map(|scene| scene.name.as_str())
                .collect();
            let name = (1..=names.len() + 1)
                .map(|i| format!("Scene {i}"))
                .find(|name| !names.contains(name.as_str()))
                .expect("one spare scene name");
            Some(Restore::Scene {
                index: clips.scenes.len(),
                value: Some(Arc::new(Scene {
                    id: fresh_id(identities, "scene")?,
                    name,
                    color: DEFAULT_SCENE_COLOR.into(),
                    cells: vec![],
                })),
            })
        }
        ClipsEdit::DuplicateScene { scene_id } => {
            let index = scene_index(clips, scene_id)?;
            grid_budget(clips.scenes.len() + 1, data.score.track_addresses().count())?;
            let mut scene = clips.scenes[index].clone();
            scene.id = fresh_id(identities, "scene")?;
            scene.name.push_str(" copy");
            for cell in &mut scene.cells {
                if let Some(clip) = &mut cell.clip {
                    clip.rekey(identities)?;
                }
            }
            Some(Restore::Scene {
                index: index + 1,
                value: Some(Arc::new(scene)),
            })
        }
        ClipsEdit::UpdateScene {
            scene_id,
            name,
            color,
        } => {
            let index = scene_index(clips, scene_id)?;
            if name.is_none() && color.is_none() {
                return Err(EditError::InvalidClipContent);
            }
            let scene = &clips.scenes[index];
            let name = label(name.as_deref(), &scene.name)?.to_owned();
            let color = color
                .as_deref()
                .map(rgb)
                .transpose()?
                .map(|rgb| format!("#{rgb:06x}"))
                .unwrap_or_else(|| scene.color.clone());
            (name != scene.name || color != scene.color).then_some(Restore::SceneFields {
                index,
                name,
                color,
            })
        }
        ClipsEdit::MoveScene {
            scene_id,
            before_scene_id,
        } => {
            let from = scene_index(clips, scene_id)?;
            let before = before_scene_id
                .as_deref()
                .map(|id| scene_index(clips, id))
                .transpose()?
                .unwrap_or(clips.scenes.len());
            let to = before - usize::from(before > from);
            (from != to).then_some(Restore::Rows { from, to })
        }
        ClipsEdit::RemoveScene { scene_id } => Some(Restore::Scene {
            index: scene_index(clips, scene_id)?,
            value: None,
        }),
        edit => return prepare_cell(data, clips, identities, document, edit),
    };
    Ok(result)
}

fn prepare_cell(
    data: &BlueData,
    clips: &Clips,
    identities: &IdentityIndex,
    document: &str,
    edit: &ClipsEdit,
) -> Result<Option<Restore>, EditError> {
    let result = match edit {
        ClipsEdit::ClearCell { slot, expected } | ClipsEdit::SetStop { slot, expected } => {
            let index = locate(data, clips, slot)?;
            let cell = index.cell(clips);
            check_expected(cell, expected)?;
            if matches!(edit, ClipsEdit::ClearCell { .. }) {
                cell.map(|_| Restore::Cells(vec![(index, None)]))
            } else if matches!(expected, ClipsExpected::Stop) {
                None
            } else {
                let replacement = index.replacement(None);
                Some(Restore::Cells(vec![(index, Some(replacement))]))
            }
        }
        ClipsEdit::CreateClip {
            slot,
            expected,
            object_type,
        } => {
            let index = locate(data, clips, slot)?;
            check_expected(index.cell(clips), expected)?;
            if matches!(expected, ClipsExpected::Clip { .. }) {
                return Err(EditError::ClipsCellChanged);
            }
            let mut clip = Clip {
                note_keys: vec![],
                id: fresh_id(identities, "clip")?,
                mode: ClipMode::OneShot,
                item: Item::Sound(Box::new(Object::new_clip(*object_type))),
            };
            clip.allocate_note_keys(identities)?;
            let incoming = index.replacement(Some(clip));
            Some(Restore::Cells(vec![(index, Some(incoming))]))
        }
        ClipsEdit::UpdateClip {
            slot,
            clip_id,
            name,
            color,
            mode,
        } => {
            let index = locate(data, clips, slot)?;
            let clip = clip_at(clips, &index, clip_id)?;
            if name.is_none() && color.is_none() && mode.is_none() {
                return Err(EditError::InvalidClipContent);
            }
            let (old_name, old_color) = clip.item.metadata();
            let name = label(name.as_deref(), old_name)?.to_owned();
            let color = color
                .as_deref()
                .map(rgb)
                .transpose()?
                .filter(|color| *color != old_color & 0xff_ffff)
                .map_or(old_color, |color| color | (0xff00_0000_u32 as i32));
            let mode = mode.unwrap_or(clip.mode);
            (old_name != name || old_color != color || clip.mode != mode).then_some(
                Restore::ClipFields {
                    index,
                    name,
                    color,
                    mode,
                },
            )
        }
        ClipsEdit::SetClipText {
            slot,
            clip_id,
            text,
        } => {
            let index = locate(data, clips, slot)?;
            let clip = clip_at(clips, &index, clip_id)?;
            let old = clip.item.text().ok_or(EditError::InvalidClipContent)?;
            if !valid_text(text) {
                return Err(EditError::InvalidProjectText);
            }
            (old != text).then(|| Restore::Text {
                index,
                text: text.clone(),
            })
        }
        ClipsEdit::DuplicateClip {
            slot,
            clip_id,
            destination_scene_id,
            expected,
        } => {
            let source = locate(data, clips, slot)?;
            let mut destination = source.clone();
            destination.scene = scene_index(clips, destination_scene_id)?;
            if source == destination {
                return Err(EditError::InvalidClipsDestination);
            }
            let mut clip = clip_at(clips, &source, clip_id)?.clone();
            check_expected(destination.cell(clips), expected)?;
            clip.rekey(identities)?;
            let incoming = destination.replacement(Some(clip));
            Some(Restore::Cells(vec![(destination, Some(incoming))]))
        }
        ClipsEdit::CreateAudioClip {
            slot,
            expected,
            name,
            path,
            channels,
            duration_seconds,
        } => {
            let index = locate(data, clips, slot)?;
            check_expected(index.cell(clips), expected)?;
            let clip = crate::project::audio_clip::AudioClip::from_audio_edit(
                &crate::project::AudioClipEdit::Create {
                    name: name.clone(),
                    path: path.clone(),
                    channels: *channels,
                    duration_seconds: *duration_seconds,
                    start_beat: 0.,
                },
            )?;
            let item = Item::Audio(Box::new(clip));
            Some(inbound_clips_cell(
                data,
                identities,
                index,
                item,
                ClipMode::OneShot,
            )?)
        }
        ClipsEdit::PasteClip {
            slot,
            expected,
            xml,
            mode,
        } => {
            let index = locate(data, clips, slot)?;
            check_expected(index.cell(clips), expected)?;
            let item = clipboard_item(data, xml)?;
            Some(inbound_clips_cell(data, identities, index, item, *mode)?)
        }
        ClipsEdit::PasteLibraryClip {
            slot,
            expected,
            source,
        } => {
            let index = locate(data, clips, slot)?;
            check_expected(index.cell(clips), expected)?;
            let item = match source {
                ClipLibrarySource::Xml { xml } => {
                    let node = crate::project::xml::Element::parse(xml)
                        .map_err(|_| EditError::InvalidSoundObjectXml)?;
                    if node.name == "audioClip" {
                        let audio = crate::project::audio_clip::AudioClip::read(&node)
                            .map_err(|_| EditError::InvalidClipContent)?;
                        Item::Audio(Box::new(audio))
                    } else {
                        Item::Sound(Box::new(data.score.library_clip_xml(node)?))
                    }
                }
                ClipLibrarySource::ProjectDefinition {
                    definition_id,
                    linked,
                } => Item::Sound(Box::new(
                    data.score.library_clip_definition(definition_id, *linked)?,
                )),
            };
            Some(inbound_clips_cell(
                data,
                identities,
                index,
                item,
                ClipMode::OneShot,
            )?)
        }
        ClipsEdit::CopyScoreClip {
            slot,
            expected,
            source,
        } => {
            let index = locate(data, clips, slot)?;
            check_expected(index.cell(clips), expected)?;
            let item = data.score.copy_root_track_item(
                identities,
                document,
                source,
                Some((&slot.group_id, &slot.track_id)),
            )?;
            Some(inbound_clips_cell(
                data,
                identities,
                index,
                item,
                ClipMode::OneShot,
            )?)
        }
        ClipsEdit::CopyClip {
            source,
            clip_id,
            destination,
            expected,
        } => {
            let source = locate(data, clips, source)?;
            let destination = locate(data, clips, destination)?;
            let clip = clip_at(clips, &source, clip_id)?;
            check_expected(destination.cell(clips), expected)?;
            if source == destination {
                None
            } else {
                let mut copy = clip.clone();
                copy.rekey(identities)?;
                let incoming = destination.replacement(Some(copy));
                Some(Restore::Cells(vec![(destination, Some(incoming))]))
            }
        }
        ClipsEdit::MoveClip {
            source,
            clip_id,
            destination,
            expected,
        } => {
            let source = locate(data, clips, source)?;
            let destination = locate(data, clips, destination)?;
            let clip = clip_at(clips, &source, clip_id)?;
            check_expected(destination.cell(clips), expected)?;
            if source == destination {
                None
            } else {
                let incoming = destination.replacement(Some(clip.clone()));
                Some(Restore::Cells(vec![
                    (source, None),
                    (destination, Some(incoming)),
                ]))
            }
        }
        _ => unreachable!("scene and grid settings use their own edits"),
    };
    Ok(result)
}

fn clipboard_item(data: &BlueData, xml: &str) -> Result<Item, EditError> {
    let node =
        crate::project::xml::Element::parse(xml).map_err(|_| EditError::InvalidSoundObjectXml)?;
    if node.name == "audioClip" {
        let clip = crate::project::audio_clip::AudioClip::read(&node)
            .map_err(|_| EditError::InvalidClipContent)?;
        Ok(Item::Audio(Box::new(clip)))
    } else {
        Ok(Item::Sound(Box::new(data.score.snapshot_sound(node)?)))
    }
}

fn inbound_clips_cell(
    data: &BlueData,
    identities: &IdentityIndex,
    index: CellIndex,
    mut item: Item,
    mode: ClipMode,
) -> Result<Restore, EditError> {
    normalize_inbound(data, &mut item)?;
    let mut clip = Clip {
        note_keys: vec![],
        id: fresh_id(identities, "clip")?,
        mode,
        item,
    };
    clip.allocate_note_keys(identities)?;
    let incoming = index.replacement(Some(clip));
    Ok(Restore::Cells(vec![(index, Some(incoming))]))
}

fn normalize_inbound(data: &BlueData, item: &mut Item) -> Result<(), EditError> {
    match item {
        Item::Sound(object) => data.score.normalize_clip_source(object)?,
        Item::Audio(audio) => {
            if audio.file().trim().is_empty()
                || audio
                    .bounds(data.score.time_context())
                    .map_or(true, |(_, duration)| {
                        !duration.is_finite() || duration <= 0.
                    })
            {
                return Err(EditError::InvalidClipContent);
            }
            audio.set_clip_start(0.);
        }
    }
    Ok(())
}

fn scene_index(clips: &Clips, id: &str) -> Result<usize, EditError> {
    clips
        .scenes
        .iter()
        .position(|scene| scene.id == id)
        .ok_or(EditError::MissingClipsScene)
}

fn locate(data: &BlueData, clips: &Clips, slot: &ClipsSlot) -> Result<CellIndex, EditError> {
    let scene = scene_index(clips, &slot.scene_id)?;
    if !data
        .score
        .track_addresses()
        .any(|(group, track)| group == slot.group_id && track == slot.track_id)
    {
        return Err(EditError::MissingClipsTrack);
    }
    Ok(CellIndex {
        scene,
        group: slot.group_id.clone(),
        track: slot.track_id.clone(),
    })
}

fn check_expected(cell: Option<&Cell>, expected: &ClipsExpected) -> Result<(), EditError> {
    let matches = match (cell.map(|cell| &cell.clip), expected) {
        (None, ClipsExpected::Keep) | (Some(None), ClipsExpected::Stop) => true,
        (Some(Some(clip)), ClipsExpected::Clip { clip_id }) => clip.id == *clip_id,
        _ => false,
    };
    matches.then_some(()).ok_or(EditError::ClipsCellChanged)
}

fn clip_at<'a>(clips: &'a Clips, index: &CellIndex, id: &str) -> Result<&'a Clip, EditError> {
    index
        .cell(clips)
        .and_then(|cell| cell.clip.as_ref())
        .filter(|clip| clip.id == id)
        .ok_or(EditError::ClipsCellChanged)
}

fn label<'a>(name: Option<&'a str>, old: &'a str) -> Result<&'a str, EditError> {
    match name {
        None => Ok(old),
        Some(value)
            if valid_text(value) && !value.trim_matches(is_ecmascript_whitespace).is_empty() =>
        {
            Ok(value)
        }
        _ => Err(EditError::InvalidClipsName),
    }
}

fn rgb(value: &str) -> Result<i32, EditError> {
    value
        .strip_prefix('#')
        .filter(|rgb| rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|rgb| i32::from_str_radix(rgb, 16).ok())
        .ok_or(EditError::InvalidClipsColor)
}

pub(super) fn grid_budget(scenes: usize, tracks: usize) -> Result<(), EditError> {
    if scenes > MAX_SCENES
        || scenes.saturating_mul(tracks.max(1)) > MAX_GRID_SLOTS
        || tracks > MAX_GRID_SLOTS
    {
        return Err(EditError::ClipsGridLimit);
    }
    Ok(())
}

// The monotonic allocator never revisits IDs it issues in this session.
// Keep IDs loaded from disk reserved even after deleting their owners.
fn fresh_id(identities: &IdentityIndex, kind: &str) -> Result<String, EditError> {
    identities.allocate(|next| {
        loop {
            let candidate = format!("blue-{kind}-{}", allocate_id(next)?.scheduled_event_id());
            if !identities.loaded_clips_id(&candidate) {
                return Ok(candidate);
            }
        }
    })
}
