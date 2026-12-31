//! Scene cells reference stable track addresses. Loading resolves the address
//! once, after the score and its shared object definitions have been validated.
use super::{
    audio_clip::AudioClip,
    score::{Object, Score},
    xml::{Element, Issue, Result, Writer, number},
};
use std::collections::{HashMap, HashSet};

mod editing;
mod placement;
pub(super) use editing::ClipsAction;
pub use editing::{
    ClipLaunchMode, ClipLaunchQuantization, ClipLibrarySource, ClipMode, ClipSoundType, ClipsCell,
    ClipsCellContent, ClipsEdit, ClipsExpected, ClipsPatch, ClipsPianoRollPatch, ClipsScene,
    ClipsSlot, ClipsSnapshot, ClipsTrack,
};
pub(super) use placement::ClipsPlacementAction;
pub use placement::{
    ClipsPlacementPatch, ClipsPlacementPreview, ClipsPlacementRequest, ClipsPlacementRow,
};

/// Category of a selected clip's shared-playback blocker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipCheckKind {
    EmptyScene,
    Track,
    Sound,
    AudioUnsupported,
}

/// A diagnostic for one selected clip. Project-wide blockers are returned as errors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClipCheckDiagnostic {
    pub clip_id: String,
    pub kind: ClipCheckKind,
    pub message: String,
}

#[derive(Retained, Clone, Debug, Default)]
pub(super) struct Clips {
    grid: ClipLaunchQuantization,
    launch: ClipLaunchMode,
    scenes: Vec<Scene>,
}
#[derive(Retained, Clone, Debug)]
pub(super) struct Scene {
    id: String,
    name: String,
    color: String,
    cells: Vec<Cell>,
}
#[derive(Retained, Clone, Debug)]
pub(super) struct Cell {
    group: String,
    track: String,
    clip: Option<Clip>,
}
#[derive(Retained, Clone, Debug)]
struct Clip {
    // Runtime only. Travel with the payload through detached cells, scenes,
    // Tracks and their inverses. Independent copies allocate new keys.
    note_keys: Vec<super::editing::identity::NodeId>,
    id: String,
    mode: ClipMode,
    item: Item,
}
#[derive(Retained, Clone, Debug)]
pub(super) enum Item {
    Audio(Box<AudioClip>),
    Sound(Box<Object>),
}

fn attr<'a>(node: &'a Element, name: &str) -> Result<&'a str> {
    let raw = node.attr(name).unwrap_or_default();
    if raw
        .trim_matches(super::format::is_ecmascript_whitespace)
        .is_empty()
    {
        return Err(node.issue(
            "value",
            Some(&format!("@{name}")),
            Some(raw),
            &format!("Missing or blank {name}."),
            "Supply the required nonblank attribute in a Clips-aware editor.",
        ));
    }
    Ok(raw)
}

fn error(node: &Element, key: &str, value: &str, msg: &str) -> Box<Issue> {
    node.issue(
        "value",
        Some(key),
        Some(value),
        msg,
        "Correct the scene, Track address or clip in a Clips-aware editor.",
    )
}

type LaunchItem<'a, T = Option<&'a Object>> = (&'a str, &'a str, &'a str, &'a str, ClipMode, T);

impl Clips {
    pub(super) fn reserved_ids(&self) -> impl Iterator<Item = &str> {
        self.scenes
            .iter()
            .flat_map(|row| {
                std::iter::once(row.id.as_str()).chain(
                    row.cells
                        .iter()
                        .filter_map(|cell| Some(cell.clip.as_ref()?.id.as_str())),
                )
            })
            .filter(|id| id.starts_with("blue-scene-") || id.starts_with("blue-clip-"))
    }

    /// Resolve only the requested scene and occupied clips, by authored ID.
    pub(super) fn check_items(
        &self,
        scene_id: &str,
        clip_id: Option<&str>,
    ) -> std::result::Result<Vec<LaunchItem<'_>>, &'static str> {
        let scene = self
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .ok_or("The scene no longer exists.")?;
        let items: Vec<_> = scene
            .cells
            .iter()
            .filter_map(|cell| {
                let clip = cell.clip.as_ref()?;
                if clip_id.is_some_and(|id| id != clip.id) {
                    return None;
                }
                let sound = match &clip.item {
                    Item::Sound(object) => Some(object.as_ref()),
                    Item::Audio(_) => None,
                };
                Some((
                    cell.group.as_str(),
                    cell.track.as_str(),
                    scene.name.as_str(),
                    clip.id.as_str(),
                    clip.mode,
                    sound,
                ))
            })
            .collect();
        if clip_id.is_some() && items.is_empty() {
            return Err("The clip no longer exists in this scene.");
        }
        Ok(items)
    }

    pub(super) fn launch_items(&self) -> impl Iterator<Item = LaunchItem<'_>> {
        self.launch_cells()
            .map(|(group, track, scene, id, mode, item)| {
                let sound = match item {
                    Item::Audio(_) => None,
                    Item::Sound(object) => Some(object.as_ref()),
                };
                (group, track, scene, id, mode, sound)
            })
    }

    pub(super) fn launch_cells(&self) -> impl Iterator<Item = LaunchItem<'_, &Item>> {
        self.scenes
            .iter()
            .flat_map(|row| row.cells.iter().map(move |cell| (&row.name, cell)))
            .filter_map(|(scene, cell)| {
                let clip = cell.clip.as_ref()?;
                Some((
                    cell.group.as_str(),
                    cell.track.as_str(),
                    scene.as_str(),
                    clip.id.as_str(),
                    clip.mode,
                    &clip.item,
                ))
            })
    }

    /// Every occupied clip with its scene id/name, clip id, display name, mode, and sound object.
    #[allow(clippy::type_complexity)]
    pub(super) fn launch_items_detailed(
        &self,
    ) -> impl Iterator<
        Item = (
            &str,
            &str,
            &str,
            &str,
            &str,
            &str,
            ClipMode,
            Option<&Object>,
        ),
    > {
        self.scenes
            .iter()
            .flat_map(|row| {
                row.cells
                    .iter()
                    .map(move |cell| (row.id.as_str(), row.name.as_str(), cell))
            })
            .filter_map(|(scene_id, scene_name, cell)| {
                let clip = cell.clip.as_ref()?;
                let sound = match &clip.item {
                    Item::Audio(_) => None,
                    Item::Sound(object) => Some(object.as_ref()),
                };
                Some((
                    cell.group.as_str(),
                    cell.track.as_str(),
                    scene_id,
                    scene_name,
                    clip.id.as_str(),
                    clip.item.metadata().0,
                    clip.mode,
                    sound,
                ))
            })
    }

    pub(super) fn sounds(&self) -> impl Iterator<Item = &Object> {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.cells)
            .filter_map(|cell| match &cell.clip.as_ref()?.item {
                Item::Sound(sound) => Some(sound.as_ref()),
                Item::Audio(_) => None,
            })
    }

    pub(super) fn sounds_mut(&mut self) -> impl Iterator<Item = &mut Object> {
        self.scenes
            .iter_mut()
            .flat_map(|scene| &mut scene.cells)
            .filter_map(|cell| match &mut cell.clip.as_mut()?.item {
                Item::Sound(sound) => Some(sound.as_mut()),
                Item::Audio(_) => None,
            })
    }

    pub(super) fn owned_items(&self) -> impl Iterator<Item = &Item> {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.cells)
            .filter_map(|cell| Some(&cell.clip.as_ref()?.item))
    }

    pub(super) fn owned_items_mut(&mut self) -> impl Iterator<Item = &mut Item> {
        self.scenes
            .iter_mut()
            .flat_map(|scene| &mut scene.cells)
            .filter_map(|cell| Some(&mut cell.clip.as_mut()?.item))
    }

    pub(super) fn audio(&self) -> impl Iterator<Item = &AudioClip> {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.cells)
            .filter_map(|cell| match &cell.clip.as_ref()?.item {
                Item::Audio(audio) => Some(audio.as_ref()),
                Item::Sound(_) => None,
            })
    }

    pub(super) fn audio_mut(&mut self) -> impl Iterator<Item = &mut AudioClip> {
        self.scenes
            .iter_mut()
            .flat_map(|scene| &mut scene.cells)
            .filter_map(|cell| match &mut cell.clip.as_mut()?.item {
                Item::Audio(audio) => Some(audio.as_mut()),
                Item::Sound(_) => None,
            })
    }

    pub(super) fn read(node: &Element, score: &Score, warnings: &mut Vec<Issue>) -> Result<Self> {
        node.shape(
            &["version", "launchQuantization", "launchMode"],
            &["scene"],
            &["scene"],
        )?;
        let version = attr(node, "version")?;
        if version != "1" {
            return Err(error(
                node,
                "@version",
                version,
                "Unsupported Clips version.",
            ));
        }
        let grid = node.attr("launchQuantization").unwrap_or("1 bar");
        let grid = ClipLaunchQuantization::read(grid).ok_or_else(|| {
            error(
                node,
                "@launchQuantization",
                grid,
                "Unsupported clip launch quantization.",
            )
        })?;
        let launch = node.attr("launchMode").unwrap_or("triggerFromStart");
        let launch = ClipLaunchMode::read(launch)
            .ok_or_else(|| error(node, "@launchMode", launch, "Unsupported clip launch mode."))?;
        let addresses = score
            .track_addresses()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect::<HashMap<_, _>>();
        let mut ids = HashSet::new();
        let mut clip_ids = HashSet::new();
        let mut scenes = Vec::new();
        for row in &node.children {
            row.shape(
                &["id", "name", "color"],
                &["stop", "clip"],
                &["stop", "clip"],
            )?;
            let id = attr(row, "id")?;
            let name = attr(row, "name")?;
            let color = attr(row, "color")?;
            if !ids.insert(id) {
                return Err(error(row, "@id", id, "Duplicate scene ID."));
            }
            if !color.starts_with('#')
                || color.len() != 7
                || !color[1..].bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(error(
                    row,
                    "@color",
                    color,
                    "Expected six RGB hex digits after #.",
                ));
            }
            let mut used = HashSet::new();
            let mut cells = Vec::new();
            for n in &row.children {
                let stop = n.name == "stop";
                if stop {
                    n.shape(&["groupId", "trackId"], &[], &[])?;
                } else {
                    n.shape(
                        &["groupId", "trackId", "id", "mode"],
                        &["soundObject", "audioClip"],
                        &[],
                    )?;
                }
                let group = attr(n, "groupId")?;
                let track = attr(n, "trackId")?;
                let address = (group, track);
                let conflict = |msg| {
                    error(
                        n,
                        "@trackId",
                        &serde_json::json!([group, track]).to_string(),
                        msg,
                    )
                };
                if !addresses.contains_key(&address) {
                    return Err(conflict("Track address is missing or ambiguous."));
                }
                if !used.insert(address) {
                    return Err(conflict("Duplicate Track address within this scene."));
                }
                let clip = if stop {
                    None
                } else {
                    let id = attr(n, "id")?;
                    let mode = attr(n, "mode")?;
                    if !clip_ids.insert(id) {
                        return Err(error(n, "@id", id, "Duplicate clip ID."));
                    }
                    let mode = ClipMode::read(mode)
                        .ok_or_else(|| error(n, "@mode", mode, "Expected oneShot or loop."))?;
                    let [payload] = n.children.as_slice() else {
                        return Err(error(
                            n,
                            "payload",
                            &n.children.len().to_string(),
                            "A clip requires exactly one payload.",
                        ));
                    };
                    Some(Clip {
                        note_keys: vec![],
                        id: id.into(),
                        mode,
                        item: Item::read(payload, score, warnings)?,
                    })
                };
                cells.push(Cell {
                    group: group.into(),
                    track: track.into(),
                    clip,
                });
            }
            cells.sort_by_key(|c| addresses[&(c.group.as_str(), c.track.as_str())]);
            scenes.push(Scene {
                id: id.into(),
                name: name.into(),
                color: color.to_ascii_lowercase(),
                cells,
            });
        }
        Ok(Self {
            grid,
            launch,
            scenes,
        })
    }
    pub(super) fn check_track_addition(
        &self,
        tracks: usize,
    ) -> std::result::Result<(), super::EditError> {
        editing::grid_budget(self.scenes.len(), tracks)
    }

    pub(super) fn detach_track_cells(&mut self, group: &str, track: Option<&str>) -> DetachedCells {
        let mut saved = vec![];
        for scene in &mut self.scenes {
            let removed = scene.cells.extract_if(.., |cell| {
                cell.group == group && track.is_none_or(|track| cell.track == track)
            });
            saved.extend(removed.map(|cell| (scene.id.clone(), cell)));
        }
        DetachedCells(saved)
    }

    pub(super) fn restore_track_cells(&mut self, cells: &DetachedCells, score: &Score) {
        if cells.0.is_empty() {
            return;
        }
        for (scene, cell) in &cells.0 {
            let owner = self
                .scenes
                .iter_mut()
                .find(|entry| entry.id == *scene)
                .expect("linear history restores the cell's scene before the Track");
            owner.cells.push(cell.clone());
        }
        self.order_by_score(score);
    }

    pub(super) fn order_by_score(&mut self, score: &Score) {
        let addresses: HashMap<_, _> = score
            .track_addresses()
            .enumerate()
            .map(|(slot, address)| (address, slot))
            .collect();
        for scene in &mut self.scenes {
            scene
                .cells
                .sort_by_key(|cell| addresses[&(cell.group.as_str(), cell.track.as_str())]);
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        let mut attrs = vec![("version", "1")];
        if self.grid != ClipLaunchQuantization::default() {
            attrs.push(("launchQuantization", self.grid.as_str()));
        }
        if self.launch != ClipLaunchMode::default() {
            attrs.push(("launchMode", self.launch.as_str()));
        }
        if self.scenes.is_empty() {
            if attrs.len() > 1 {
                w.empty("clips", &attrs);
            }
            return;
        }
        w.open("clips", &attrs);
        for row in &self.scenes {
            let fields = [
                ("id", row.id.as_str()),
                ("name", row.name.as_str()),
                ("color", row.color.as_str()),
            ];
            if row.cells.is_empty() {
                w.empty("scene", &fields);
                continue;
            }
            w.open("scene", &fields);
            for cell in &row.cells {
                let mut attrs = vec![
                    ("groupId", cell.group.as_str()),
                    ("trackId", cell.track.as_str()),
                ];
                if let Some(c) = &cell.clip {
                    attrs.extend([("id", c.id.as_str()), ("mode", c.mode.as_str())]);
                    w.open("clip", &attrs);
                    match &c.item {
                        Item::Audio(a) => a.write(w),
                        Item::Sound(s) => s.write_live(w),
                    }
                    w.close("clip");
                } else {
                    w.empty("stop", &attrs);
                }
            }
            w.close("scene");
        }
        w.close("clips");
    }
}

#[derive(Retained, Debug, Default)]
pub(super) struct DetachedCells(Vec<(String, Cell)>);

impl Item {
    fn metadata(&self) -> (&str, i32) {
        match self {
            Self::Audio(audio) => (audio.name(), audio.color()),
            Self::Sound(sound) => sound.clip_metadata(),
        }
    }

    fn swap_name(&mut self, name: String) -> String {
        match self {
            Self::Audio(audio) => audio.swap_clip_name(name),
            Self::Sound(sound) => sound.swap_clip_name(name),
        }
    }

    fn swap_color(&mut self, color: i32) -> i32 {
        match self {
            Self::Audio(audio) => audio.swap_clip_color(color),
            Self::Sound(sound) => sound.swap_clip_color(color),
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Sound(sound) => sound.bin_text(),
            Self::Audio(_) => None,
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Sound(sound) => sound.bin_text_mut(),
            Self::Audio(_) => None,
        }
    }

    fn read(node: &Element, score: &Score, warnings: &mut Vec<Issue>) -> Result<Self> {
        let (item, (start, length)) = if node.name == "audioClip" {
            let audio = AudioClip::read(node)?;
            let bounds = audio
                .bounds(score.time_context())
                .map_err(|reason| node.unsupported(reason))?;
            (Self::Audio(Box::new(audio)), bounds)
        } else {
            let object = score.read_clip(node, warnings)?;
            let bounds = (object.start(), object.duration());
            (Self::Sound(Box::new(object)), bounds)
        };
        if start != 0.0 {
            return Err(error(
                node.one("startTime").unwrap_or(node),
                "startTime",
                &number(start),
                "The outer clip start must be zero.",
            ));
        }
        if length <= 0.0 {
            return Err(error(
                node.one("subjectiveDuration")
                    .or_else(|| node.one("duration"))
                    .unwrap_or(node),
                "subjectiveDuration",
                &number(length),
                "A clip needs a finite positive duration.",
            ));
        }
        if let Self::Audio(audio) = &item
            && audio.file().trim().is_empty()
        {
            return Err(error(
                node.one("audioFile").unwrap_or(node),
                "audioFile",
                audio.file(),
                "An audio clip needs a nonblank file path.",
            ));
        }
        Ok(item)
    }
}

impl Clips {
    pub(super) fn starts_from_beginning(&self) -> bool {
        self.launch == ClipLaunchMode::TriggerFromStart
    }
}
