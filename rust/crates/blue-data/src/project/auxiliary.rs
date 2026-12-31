//! Blue Live storage follows LiveData and live/live-object-bins.ts. Validate
//! dimensions before allocating and preserve set references even when stale.
use super::xml::{Element, Result, Writer};
use super::{Issue, score::Object};
use std::collections::HashSet;

mod pattern_grid;
pub use pattern_grid::BlueLivePatternGridPatch;
mod piano_roll;
pub use piano_roll::BlueLivePianoRollPatch;
mod editing;
pub(super) use editing::BlueLiveAction;
pub use editing::{
    BlueLiveCell, BlueLiveEdit, BlueLivePatch, BlueLiveSet, BlueLiveSlot, BlueLiveSnapshot,
    BlueLiveSoundType,
};
mod trigger;
pub use trigger::{
    BlueLiveBatch, BlueLiveField, BlueLiveNote, BlueLiveOnLoad, BlueLiveRun, BlueLiveRuntimes,
    BlueLiveTrigger, BlueLiveTriggerRequest,
};

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

type Grid = Vec<Vec<Option<LiveObject>>>;

#[derive(Retained, Clone, Debug)]
struct LiveObject {
    id: String,
    // Document-local keys travel with the cell through moves and structural undo.
    note_keys: Vec<super::editing::identity::NodeId>,
    key: i64,
    midi: i64,
    enabled: bool,
    sound: Option<Box<Object>>,
}

#[derive(Retained, Clone, Debug)]
struct LiveSet {
    name: String,
    ids: Vec<String>,
}

#[derive(Retained, Clone, Debug)]
pub(super) struct LiveData {
    command_line: String,
    command_line_enabled: bool,
    command_line_override: bool,
    repeat: i64,
    tempo: i64,
    repeat_enabled: bool,
    live_code_text: String,
    bins: Grid,
    sets: Vec<LiveSet>,
}

impl LiveData {
    pub(super) fn read(
        node: Option<&Element>,
        score: &super::score::Score,
        warnings: &mut Vec<Issue>,
    ) -> Result<Self> {
        let mut live = Self {
            command_line: "csound -Wdo devaudio -L stdin".into(),
            command_line_enabled: false,
            command_line_override: false,
            repeat: 4,
            tempo: 60,
            repeat_enabled: false,
            live_code_text: String::new(),
            bins: vec![vec![None; 8]],
            sets: vec![],
        };
        let Some(node) = node else { return Ok(live) };
        node.shape(
            &[],
            &[
                "commandLine",
                "commandLineEnabled",
                "commandLineOverride",
                "liveObjectBins",
                "liveObjectSetList",
                "repeat",
                "tempo",
                "repeatEnabled",
                "liveCodeText",
                "liveObject",
                "soundObject",
            ],
            &["liveObject", "soundObject"],
        )?;
        if let Some(sound) = node.one("soundObject") {
            return Err(sound.unsupported("Legacy Live objects without persistent IDs"));
        }
        let mut ids = HashSet::new();
        if let Some(bins) = node.one("liveObjectBins") {
            live.bins = read_live_grid(bins, &mut ids, warnings)?;
        }
        if node.one("liveObject").is_some() {
            if live.bins.iter().flatten().any(Option::is_some) {
                return Err(node.required("liveObjectBins")?.issue(
                    "conflict",
                    None,
                    None,
                    "Legacy Live objects coexist with a populated current grid.",
                    "Keep one authoritative Live grid.",
                ));
            }
            let legacy = node
                .many("liveObject")
                .map(|object| LiveObject::read(object, &mut ids, warnings).map(Some))
                .collect::<Result<_>>()?;
            live.bins = vec![legacy];
        }
        score.resolve_live(
            node,
            live.bins
                .iter_mut()
                .flatten()
                .flatten()
                .filter_map(|cell| cell.sound.as_deref_mut()),
        )?;
        if let Some(sets) = node.one("liveObjectSetList") {
            sets.shape(&[], &["liveObjectSet"], &["liveObjectSet"])?;
            for set in sets.many("liveObjectSet") {
                set.shape(&["name"], &["liveObjectRef"], &["liveObjectRef"])?;
                let mut refs = vec![];
                for entry in set.many("liveObjectRef") {
                    let id = entry.text()?;
                    if id.trim().is_empty() {
                        return Err(entry.issue(
                            "value",
                            None,
                            Some(id),
                            "Live set reference must be nonempty.",
                            "Supply a saved Live object ID.",
                        ));
                    }
                    if !ids.contains(id) {
                        warnings.push(
                            entry.issue(
                                "P-LIVE-UNRESOLVED-REF",
                                None,
                                Some(id),
                                "Saved Live set references a missing object.",
                                "The ID is retained on save; applying this set has no effect for this missing target.",
                            ).warning(),
                        );
                    }
                    refs.push(id.into());
                }
                live.sets.push(LiveSet {
                    name: set.attr("name").unwrap_or_default().into(),
                    ids: refs,
                });
            }
        }

        // Reserve all authored IDs and stale references before filling empty
        // slots. A new ID must not change which objects a saved set activates.
        ids.extend(live.sets.iter().flat_map(|set| set.ids.iter().cloned()));
        let mut available = (1..)
            .map(|i: usize| format!("live-{i}"))
            .filter(|id| !ids.contains(id));
        for object in live.bins.iter_mut().flatten().flatten() {
            if object.id.is_empty() {
                object.id = available.next().expect("finite Live grid");
            }
        }

        // Older Live sections missing both flags implicitly enabled command-line override.
        let enabled = node.one("commandLineEnabled");
        let override_flag = node.one("commandLineOverride");
        let legacy_flags = enabled.is_none() && override_flag.is_none();
        live.command_line_enabled = enabled
            .map(Element::boolean)
            .transpose()?
            .unwrap_or(legacy_flags);
        live.command_line_override = override_flag
            .map(Element::boolean)
            .transpose()?
            .unwrap_or(legacy_flags);
        if let Some(value) = node.one("commandLine") {
            live.command_line = value.text()?.into();
        }
        if let Some(value) = node.one("repeat") {
            live.repeat = value.integer(1, MAX_SAFE_INTEGER)?;
        }
        if let Some(value) = node.one("tempo") {
            live.tempo = value.integer(1, MAX_SAFE_INTEGER)?;
        }
        if let Some(value) = node.one("repeatEnabled") {
            live.repeat_enabled = value.boolean()?;
        }
        if let Some(value) = node.one("liveCodeText") {
            live.live_code_text = value.text()?.into();
        }
        Ok(live)
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open("liveData", &[]);
        w.leaf("commandLine", &self.command_line);
        w.leaf("commandLineEnabled", self.command_line_enabled);
        w.leaf("commandLineOverride", self.command_line_override);
        w.open(
            "liveObjectBins",
            &[
                ("columns", &self.bins.len().to_string()),
                ("rows", &self.bins[0].len().to_string()),
            ],
        );
        for bin in &self.bins {
            w.open("bin", &[]);
            for cell in bin {
                if let Some(object) = cell {
                    w.open("liveObject", &[("uniqueId", &object.id)]);
                    w.leaf("keyTrigger", object.key);
                    w.leaf("midiTrigger", object.midi);
                    w.leaf("enabled", object.enabled);
                    if let Some(sound) = &object.sound {
                        sound.write_live(w);
                    }
                    w.close("liveObject");
                } else {
                    w.empty("null", &[]);
                }
            }
            w.close("bin");
        }
        w.close("liveObjectBins");
        if self.sets.is_empty() {
            w.empty("liveObjectSetList", &[]);
        } else {
            w.open("liveObjectSetList", &[]);
            for set in &self.sets {
                let attrs = [("name", set.name.as_str())];
                if set.ids.is_empty() {
                    w.empty("liveObjectSet", &attrs);
                    continue;
                }
                w.open("liveObjectSet", &attrs);
                for id in &set.ids {
                    w.leaf("liveObjectRef", id);
                }
                w.close("liveObjectSet");
            }
            w.close("liveObjectSetList");
        }
        w.leaf("repeat", self.repeat);
        w.leaf("tempo", self.tempo);
        w.leaf("repeatEnabled", self.repeat_enabled);
        w.leaf("liveCodeText", &self.live_code_text);
        w.close("liveData");
    }
}

impl LiveObject {
    fn read(node: &Element, ids: &mut HashSet<String>, warnings: &mut Vec<Issue>) -> Result<Self> {
        node.shape(
            &["uniqueId"],
            &["keyTrigger", "midiTrigger", "enabled", "soundObject"],
            &[],
        )?;
        let id = node.attr("uniqueId").unwrap_or_default();
        if node.attr("uniqueId").is_some() && id.trim().is_empty() {
            return Err(node.issue(
                "value",
                Some("@uniqueId"),
                Some(id),
                "Live object ID must be nonempty.",
                "Supply a nonempty ID or omit a historical ID.",
            ));
        }
        if !id.is_empty() && !ids.insert(id.into()) {
            return Err(node.issue(
                "reference",
                Some("@uniqueId"),
                Some(id),
                "Duplicate Live object identity.",
                "Assign distinct Live object IDs.",
            ));
        }
        let trigger = |field, max| {
            node.one(field)
                .map(|n| n.integer(-1, max))
                .transpose()
                .map(|v| v.unwrap_or(-1))
        };
        Ok(Self {
            id: id.into(),
            note_keys: Vec::new(),
            key: trigger("keyTrigger", i32::MAX.into())?,
            midi: trigger("midiTrigger", 127)?,
            enabled: node.bool_or("enabled", false)?,
            sound: node
                .one("soundObject")
                .map(|n| Object::read_live_cell(n, warnings))
                .transpose()?
                .map(Box::new),
        })
    }
}

fn read_live_grid(
    node: &Element,
    ids: &mut HashSet<String>,
    warnings: &mut Vec<Issue>,
) -> Result<Grid> {
    node.shape(&["columns", "rows"], &["bin"], &["bin"])?;
    let columns = node.attr_int("columns", 1, MAX_SAFE_INTEGER)?;
    let rows = node.attr_int("rows", 1, MAX_SAFE_INTEGER)?;
    if node.many("bin").count() as i64 != columns {
        return Err(node.issue(
            "cardinality",
            None,
            None,
            "Live grid column count does not match its declared dimensions.",
            "Supply exactly the declared number of bins.",
        ));
    }
    let mut grid = vec![];
    for bin in node.many("bin") {
        bin.shape(&[], &["null", "liveObject"], &["null", "liveObject"])?;
        if bin.children.len() as i64 != rows {
            return Err(bin.issue(
                "cardinality",
                None,
                None,
                "Live grid row count does not match its declared dimensions.",
                "Supply exactly the declared number of ordered slots.",
            ));
        }
        let mut cells = vec![];
        for cell in &bin.children {
            if cell.name == "null" {
                cell.shape(&[], &[], &[])?;
                cells.push(None);
            } else {
                cells.push(Some(LiveObject::read(cell, ids, warnings)?));
            }
        }
        grid.push(cells);
    }
    Ok(grid)
}

impl LiveData {
    pub(super) fn reserved_ids(&self) -> impl Iterator<Item = &str> {
        self.bins
            .iter()
            .flatten()
            .flatten()
            .map(|object| object.id.as_str())
            .chain(
                self.sets
                    .iter()
                    .flat_map(|set| set.ids.iter().map(String::as_str)),
            )
    }

    pub(super) fn sounds_mut(&mut self) -> impl Iterator<Item = &mut Object> {
        self.bins
            .iter_mut()
            .flatten()
            .flatten()
            .filter_map(|o| o.sound.as_deref_mut())
    }

    pub(super) fn sounds(&self) -> impl Iterator<Item = &Object> {
        self.bins
            .iter()
            .flatten()
            .flatten()
            .filter_map(|o| o.sound.as_deref())
    }
}
