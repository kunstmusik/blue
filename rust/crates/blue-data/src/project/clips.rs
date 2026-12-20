//! Scene cells reference stable track addresses. Loading resolves the address
//! once, after the score and its shared object definitions have been validated.
use super::{
    audio_clip::AudioClip,
    score::{Object, Score},
    xml::{Element, Issue, Result, Writer, number},
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub(super) struct Clips {
    grid: String,
    launch: String,
    scenes: Vec<Scene>,
}
#[derive(Clone, Debug)]
struct Scene {
    id: String,
    name: String,
    color: String,
    cells: Vec<Cell>,
}
#[derive(Clone, Debug)]
struct Cell {
    group: String,
    track: String,
    clip: Option<Clip>,
}
#[derive(Clone, Debug)]
struct Clip {
    id: String,
    mode: String,
    item: Item,
}
#[derive(Clone, Debug)]
enum Item {
    Audio(Box<AudioClip>),
    Sound(Box<Object>),
}

fn attr<'a>(node: &'a Element, name: &str) -> Result<&'a str> {
    let raw = node.attr(name).unwrap_or_default();
    if raw.trim().is_empty() {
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

impl Clips {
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
        if !matches!(grid, "1 bar" | "1/2" | "1/4" | "1/8" | "1/16" | "None") {
            return Err(error(
                node,
                "@launchQuantization",
                grid,
                "Unsupported clip launch quantization.",
            ));
        }
        let launch = node.attr("launchMode").unwrap_or("triggerFromStart");
        if !matches!(
            launch,
            "triggerFromStart" | "legatoFromClip" | "legatoFromProject"
        ) {
            return Err(error(
                node,
                "@launchMode",
                launch,
                "Unsupported clip launch mode.",
            ));
        }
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
                    if !matches!(mode, "oneShot" | "loop") {
                        return Err(error(n, "@mode", mode, "Expected oneShot or loop."));
                    }
                    let [payload] = n.children.as_slice() else {
                        return Err(error(
                            n,
                            "payload",
                            &n.children.len().to_string(),
                            "A clip requires exactly one payload.",
                        ));
                    };
                    Some(Clip {
                        id: id.into(),
                        mode: mode.into(),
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
            grid: grid.into(),
            launch: launch.into(),
            scenes,
        })
    }
    pub(super) fn references_track(&self, group: &str, track: Option<&str>) -> bool {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.cells)
            .any(|cell| cell.group == group && track.is_none_or(|track| cell.track == track))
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
        if self.grid != "1 bar" {
            attrs.push(("launchQuantization", &self.grid));
        }
        if self.launch != "triggerFromStart" {
            attrs.push(("launchMode", &self.launch));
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

impl Item {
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
