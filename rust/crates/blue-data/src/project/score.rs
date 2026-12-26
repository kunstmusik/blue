//! Score XML follows the MIT TypeScript contract in `score/score.ts` and
//! `sound-objects/` at `d88265794`.

mod audition;
pub(super) mod automation;
pub(super) mod automation_range;
mod clips_transfer;
pub(super) mod freeze;
mod generators;
mod group;
pub(in crate::project) use clips_transfer::{ClipTrack, TrackItemRef};
mod java_random;
pub(super) mod jmask;
mod library;
pub(super) mod line_editing;
pub use library::ProjectSoundObject;
pub(super) mod audio_repair;
pub(super) mod layers;
pub(super) mod machine;
pub(super) mod media;
pub(super) mod nodes;
pub(super) mod object_properties;
pub(super) mod pattern_grid;
mod scheduled_track;
pub(super) mod script_editing;
pub(in crate::project) mod scripts;
pub(super) mod selection;
pub(super) mod sound_object_editing;
pub(super) mod structure;
pub(super) mod timeline;
pub(super) mod timing_geometry;
pub(super) mod tracker;
use super::{bsb::Line, xml::Issue};
pub(super) mod patterns;
pub(super) mod piano;
pub(super) mod placement;
use group::Group;
pub(super) mod processors;
mod render;
use generators::PatternGrid;
use processors::Chain;
pub use render::PreparedTrackStretch;
pub(super) use render::{ImportedScoreObject, imported_score_objects};
use std::collections::{HashMap, HashSet};

use super::instrument::GenericInstrument;
use super::timing::{MAX_SAFE_INTEGER, ScoreTiming, TimeState};
use super::xml::{Element, Result, Writer};
use crate::time::TimeContext;
use placement::{Coordinate, SoundObjectFields, TimeBehavior};
use std::sync::Arc;

const MAX_SCORE_EVENT_BYTES: usize = 16 * 1024 * 1024;

const POLY_OBJECT: &str = "blue.soundObject.PolyObject";
const GENERIC_SCORE: &str = "blue.soundObject.GenericScore";
const DEFAULT_GENERIC_SCORE: &str = "i1 0 2 3 4 5";
const PROCESSORS: &str = "noteProcessorChain";
const BASIC_FIELDS: &[&str] = &[
    "name",
    "backgroundColor",
    "timeBehavior",
    "repeatPoint",
    PROCESSORS,
];

fn track_instrument_prefix(root: &Element, id_prefix: &str) -> String {
    fn reserve(node: &Element, namespace: &str, occupied: &mut HashSet<usize>) {
        let id = match node.name.as_str() {
            "parameter" => node.attr("uniqueId"),
            "parameterId" => node.text().ok(),
            _ => None,
        };
        if let Some((ordinal, _)) = id
            .and_then(|id| id.strip_prefix(namespace))
            .and_then(|suffix| suffix.split_once('-'))
            && let Ok(ordinal) = ordinal.parse()
        {
            occupied.insert(ordinal);
        }
        for child in &node.children {
            reserve(child, namespace, occupied);
        }
    }

    // A synthesized ID must never give an existing reference a new target.
    // Leave room for both BSB and BlueX7 loaders to append their own suffixes.
    let namespace = format!("{id_prefix}-track-");
    let mut occupied = HashSet::new();
    reserve(root, &namespace, &mut occupied);
    let ordinal = (0..occupied.len())
        .find(|ordinal| !occupied.contains(ordinal))
        .unwrap_or(occupied.len());
    format!("{namespace}{ordinal}")
}

#[derive(Clone, Debug)]
pub(super) struct Score {
    pub(super) timing: ScoreTiming,
    pub(super) context: Arc<TimeContext>,
    mute_solo_mode: MuteSoloMode,
    groups: Vec<Group>,
    library: Vec<(String, Object)>,
    historical_ids: HashMap<String, String>,
    chain: Chain,
    presets: Vec<(String, Chain)>,
}

#[derive(Clone, Copy, Debug)]
enum MuteSoloMode {
    Event,
    Audio,
}

#[derive(Debug, Default)]
pub(super) struct RenderedNotes {
    pub(super) lines: Vec<String>,
    pub(super) generated_tables: String,
    pub(super) qualified_track_audio: bool,
    pub(super) stretched_audio: bool,
    pub(super) stretch_tables: Vec<u32>,
    pub(super) duration: f64,
}

impl nodes::ScoreNode<'_> {
    // Frozen originals are stored dependencies. Keep them outside the
    // editable topology, whose children have placement keys and UI targets.
    fn stored_children(self) -> impl Iterator<Item = Self> {
        let original = match self.0 {
            nodes::ScoreNodeKind::Placement(Object {
                content: Content::Frozen { original, .. },
                ..
            }) => original
                .as_deref()
                .map(|object| Self(nodes::ScoreNodeKind::Placement(object))),
            _ => None,
        };
        self.children().chain(original)
    }
}

impl super::BlueData {
    /// Traverse stored templates once, including unplaced library objects and
    /// Blue Live. Instances refer to library entries, so no expansion is needed.
    pub(super) fn machine_instruments(&self) -> Vec<&super::instrument::GenericInstrument> {
        use nodes::{ScoreNode, ScoreNodeKind};
        fn collect<'a>(
            node: ScoreNode<'a>,
            templates: &mut Vec<&'a super::instrument::GenericInstrument>,
        ) {
            if let ScoreNodeKind::Placement(object) = node.0
                && let Content::Machine(machine) = &object.content
            {
                templates.push(&machine.template);
            }
            for child in node.stored_children() {
                collect(child, templates);
            }
        }
        let mut templates = vec![];
        for root in self.stored_score_roots() {
            collect(root, &mut templates);
        }
        templates
    }

    /// Authored postprocessing can call a project opcode just like an
    /// instrument body. Inspect stored templates without rendering score.
    pub(super) fn audio_post_code(&self) -> Vec<&str> {
        use nodes::{ScoreNode, ScoreNodeKind};
        fn collect<'a>(node: ScoreNode<'a>, sources: &mut Vec<&'a str>) {
            if let ScoreNodeKind::Placement(object) = node.0
                && let Content::Audio { post, .. } = &object.content
            {
                sources.push(post);
            }
            for child in node.stored_children() {
                collect(child, sources);
            }
        }
        let mut sources = vec![];
        for root in self.stored_score_roots() {
            collect(root, &mut sources);
        }
        sources
    }

    /// Collect authored media references regardless of their current render
    /// range, mute state or whether the file exists on the host.
    pub fn stored_audio_paths(&self) -> HashSet<&str> {
        use nodes::{ScoreNode, ScoreNodeKind};
        fn collect<'a>(node: ScoreNode<'a>, paths: &mut HashSet<&'a str>) {
            match node.0 {
                ScoreNodeKind::Placement(Object {
                    content: Content::Audio { file, .. },
                    ..
                }) if !file.is_empty() => {
                    paths.insert(file);
                }
                ScoreNodeKind::Placement(Object {
                    content: Content::Frozen { file, .. },
                    ..
                }) => {
                    paths.insert(file);
                }
                ScoreNodeKind::Clip { clip, .. } => {
                    paths.insert(clip.file());
                }
                _ => {}
            }
            for child in node.stored_children() {
                collect(child, paths);
            }
        }
        let mut paths: HashSet<_> = self
            .clips
            .iter()
            .flat_map(super::clips::Clips::audio)
            .map(super::audio_clip::AudioClip::file)
            .collect();
        for root in self.stored_score_roots() {
            collect(root, &mut paths);
        }
        paths
    }

    fn stored_score_roots(&self) -> impl Iterator<Item = nodes::ScoreNode<'_>> {
        self.score.group_nodes().chain(
            self.score
                .library
                .iter()
                .map(|(_, object)| object)
                .chain(self.live.sounds())
                .chain(self.clips.iter().flat_map(super::clips::Clips::sounds))
                .map(|object| nodes::ScoreNode(nodes::ScoreNodeKind::Placement(object))),
        )
    }

    pub(super) fn references_automation(&self, ids: &HashSet<&str>) -> bool {
        !self.automation_ids().is_disjoint(ids)
    }

    pub(super) fn automation_ids(&self) -> HashSet<&str> {
        use nodes::{ScoreNode, ScoreNodeKind};
        fn collect<'a>(node: ScoreNode<'a>, ids: &mut HashSet<&'a str>) {
            if let ScoreNodeKind::Layer(layer) = node.0 {
                ids.extend(layer.automation_ids.iter().map(String::as_str));
            }
            for child in node.stored_children() {
                collect(child, ids);
            }
        }
        let mut ids = HashSet::new();
        for root in self.stored_score_roots() {
            collect(root, &mut ids);
        }
        ids
    }
}

impl Score {
    pub(super) fn unique_track_group_slot(&self, association: &str) -> Option<usize> {
        let mut found = None;
        for (index, group) in self.groups.iter().enumerate() {
            if let Group::Tracks { id, .. } = group
                && id == association
            {
                if found.is_some() {
                    return None;
                }
                found = Some(index);
            }
        }
        found
    }

    pub(super) fn track_group_name(&self, slot: usize) -> Option<&str> {
        match self.groups.get(slot)? {
            Group::Tracks { name, .. } => Some(name.as_str()),
            _ => None,
        }
    }

    pub(super) fn track_group_name_mut(&mut self, slot: usize) -> Option<&mut String> {
        match self.groups.get_mut(slot)? {
            Group::Tracks { name, .. } => Some(name),
            _ => None,
        }
    }

    pub(super) fn track_flags_use_mixer(&self, mixer_enabled: bool) -> bool {
        mixer_enabled && matches!(self.mute_solo_mode, MuteSoloMode::Audio)
    }

    pub(super) fn end_beat(&self) -> f64 {
        let layer_end = |layer: &SoundLayer| {
            let objects = layer.objects.iter().map(|o| o.start() + o.duration());
            let clips = layer.audio.iter().filter_map(|(_, clip)| {
                let (start, duration) = clip.bounds(self.time_context()).ok()?;
                Some(start + duration)
            });
            objects.chain(clips).fold(0., f64::max)
        };
        self.groups
            .iter()
            .map(|group| match group {
                Group::Poly(root) => match &root.content {
                    Content::Poly(poly) => poly.layers.iter().map(layer_end).fold(0., f64::max),
                    _ => root.start() + root.duration(),
                },
                Group::Tracks { layers, .. } => layers.iter().map(layer_end).fold(0., f64::max),
                // Pattern sources are templates. Only placed steps occupy time.
                Group::Patterns(p) => p
                    .rows
                    .iter()
                    .filter_map(|r| {
                        let last = r.steps.rfind('1')?;
                        Some(last as f64 * p.length as f64 + r.object.duration())
                    })
                    .fold(0., f64::max),
            })
            .fold(0., f64::max)
            .min(f64::MAX)
    }

    pub(super) fn read(
        root: &Element,
        id_prefix: &str,
        sample_rate: u32,
        warnings: &mut Vec<Issue>,
    ) -> Result<Self> {
        let fallback = Element::container("score", format!("{}/score", root.path));
        let node = root.one("score").unwrap_or(&fallback);
        node.shape(
            &["trackLayerMuteSoloMode"],
            &[
                "timeContext",
                "timeState",
                PROCESSORS,
                "soundObject",
                "polyObject",
                "trackLayerGroup",
                "patternsLayerGroup",
            ],
            &[
                "soundObject",
                "polyObject",
                "trackLayerGroup",
                "patternsLayerGroup",
            ],
        )?;
        let mute_solo_mode = match node.attr("trackLayerMuteSoloMode") {
            None | Some("event") => MuteSoloMode::Event,
            Some("audio") => MuteSoloMode::Audio,
            Some(value) => {
                return Err(node.issue(
                    "value",
                    Some("@trackLayerMuteSoloMode"),
                    Some(value),
                    "Unsupported track mute/solo mode.",
                    "Use event or audio.",
                ));
            }
        };
        let timing = ScoreTiming::read(node)?;
        let context = Arc::new(timing.context(sample_rate).map_err(|msg| {
            node.issue(
                "value",
                None,
                None,
                msg,
                "Supply a supported score time context.",
            )
        })?);
        let mut groups = Vec::new();
        let mut ids = HashSet::new();
        let mut track_prefix = None;
        for group in &node.children {
            match group.name.as_str() {
                "soundObject" | "polyObject" => groups.push(Group::Poly(Box::new(Object::read(
                    group, true, false, &context, warnings,
                )?))),
                "trackLayerGroup" => {
                    let prefix = track_prefix
                        .get_or_insert_with(|| track_instrument_prefix(root, id_prefix));
                    groups.push(Group::read_tracks(
                        group, &mut ids, &context, prefix, warnings,
                    )?)
                }
                "patternsLayerGroup" => {
                    groups.push(Group::Patterns(patterns::Patterns::read(
                        group, &context, warnings,
                    )?));
                }
                _ => {}
            }
        }
        // An explicit empty score remains empty. Historical projects without
        // a score inherit the constructor's initial SoundObject layer group.
        if root.one("score").is_none() {
            groups.push(Self::authored_poly_group());
        }
        let mut historical_ids = HashMap::new();
        let mut library = read_library(root, &context, &mut historical_ids, warnings)?;
        // Only unambiguous source ordinals may refer to an anonymous entry.
        // Persist the stable ID, so reordering a saved library is safe.
        if !historical_ids.is_empty() {
            for object in groups
                .iter_mut()
                .flat_map(Group::objects_mut)
                .chain(library.iter_mut().map(|(_, o)| o))
            {
                object.remap(&historical_ids);
            }
        }
        let index: HashMap<_, _> = library
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.as_str(), i))
            .collect();
        let mut depth = vec![None; library.len()];
        let mut tracks = node
            .many("trackLayerGroup")
            .filter_map(|g| g.one("tracks"))
            .flat_map(|t| t.many("track"))
            .flat_map(|t| t.many("soundObject"));
        for group in &groups {
            for object in group.objects() {
                if matches!(group, Group::Tracks { .. }) {
                    // Mixed Tracks retain object order and store clips separately.
                    let source = tracks
                        .next()
                        .ok_or_else(|| node.unsupported("missing Track object source"))?;
                    object.validate_refs(source, &library, &index, &mut depth, 0, false)?;
                    if object.electron_rejects_track_placement(&library, &index) {
                        warnings.push(source.issue(
                            "TRACK-ELECTRON-PLACEMENT", Some("@type"), source.attr("type"),
                            "Blue retained a nested timeline or AudioFile on a Track.",
                            "Move the object to a SoundObject layer before opening in Electron.",
                        ).warning());
                    }
                } else {
                    object.validate_refs(node, &library, &index, &mut depth, 0, false)?;
                }
            }
        }
        for (_, object) in &library {
            object.validate_refs(node, &library, &index, &mut depth, 0, false)?;
        }
        Ok(Self {
            timing,
            context,
            mute_solo_mode,
            groups,
            library,
            historical_ids,
            chain: Chain::read(node)?,
            presets: Chain::read_map(root.one("noteProcessorChainMap"))?,
        })
    }

    pub(super) fn has_tracks(&self) -> bool {
        self.groups
            .iter()
            .any(|g| matches!(g,Group::Tracks{layers,..} if !layers.is_empty()))
    }

    pub(super) fn track_addresses(&self) -> impl Iterator<Item = (&str, &str)> {
        self.groups
            .iter()
            .filter_map(|g| match g {
                Group::Tracks { id, layers, .. } => Some((id.as_str(), layers)),
                _ => None,
            })
            .flat_map(|(group, layers)| {
                layers
                    .iter()
                    .filter_map(move |l| l.id.as_deref().map(|id| (group, id)))
            })
    }
    pub(super) fn clip_track_labels(
        &self,
    ) -> impl Iterator<Item = (&str, &str, &str, &str)> + Clone {
        self.groups
            .iter()
            .filter_map(|group| match group {
                Group::Tracks {
                    id, name, layers, ..
                } => Some((id.as_str(), name.as_str(), layers)),
                _ => None,
            })
            .flat_map(|(group, name, layers)| {
                layers.iter().filter_map(move |layer| {
                    Some((group, layer.id.as_deref()?, name, layer.name.as_str()))
                })
            })
    }

    pub(super) fn instrument_track_layers(
        &self,
    ) -> impl Iterator<Item = (usize, usize, &str, &str, &SoundLayer)> {
        self.groups.iter().enumerate().flat_map(|(group, entry)| {
            let (group_id, layers) = match entry {
                Group::Tracks { id, layers, .. } => (id.as_str(), layers.as_slice()),
                _ => ("", &[][..]),
            };
            layers.iter().enumerate().filter_map(move |(row, layer)| {
                Some((group, row, group_id, layer.id.as_deref()?, layer))
            })
        })
    }

    pub(super) fn track_instruments(&self) -> impl Iterator<Item = (&str, &GenericInstrument)> {
        self.instrument_track_layers()
            .filter_map(|(_, _, _, id, layer)| Some((id, layer.instrument.as_deref()?)))
    }

    pub(super) fn track_instrument(&self, group: usize, row: usize) -> Option<&GenericInstrument> {
        let Group::Tracks { layers, .. } = self.groups.get(group)? else {
            return None;
        };
        layers.get(row)?.instrument.as_deref()
    }

    pub(super) fn track_instrument_mut(
        &mut self,
        group: usize,
        row: usize,
    ) -> Option<&mut GenericInstrument> {
        let Group::Tracks { layers, .. } = self.groups.get_mut(group)? else {
            return None;
        };
        layers.get_mut(row)?.instrument.as_deref_mut()
    }

    pub(super) fn track_routing_keys(&self) -> impl Iterator<Item = &str> {
        self.groups
            .iter()
            .filter_map(|group| match group {
                Group::Tracks { layers, .. } => Some(layers),
                _ => None,
            })
            .flatten()
            .flat_map(|layer| layer.id.as_deref().into_iter().chain([layer.name.as_str()]))
    }

    pub(super) fn time_context(&self) -> &TimeContext {
        &self.context
    }
    pub(super) fn resolve_live<'a>(
        &self,
        node: &Element,
        cells: impl Iterator<Item = &'a mut Object>,
    ) -> Result<()> {
        let index = self
            .library
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.as_str(), i))
            .collect();
        let mut depth = vec![None; self.library.len()];
        for object in cells {
            object.remap(&self.historical_ids);
            object.validate_refs(node, &self.library, &index, &mut depth, 0, false)?;
        }
        Ok(())
    }

    pub(super) fn read_clip(&self, node: &Element, warnings: &mut Vec<Issue>) -> Result<Object> {
        let mut object = Object::read(node, false, false, self.time_context(), warnings)?;
        object.remap(&self.historical_ids);
        let index = self
            .library
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.as_str(), i))
            .collect();
        object.validate_refs(
            node,
            &self.library,
            &index,
            &mut vec![None; self.library.len()],
            0,
            true,
        )?;
        if object.electron_rejects_track_placement(&self.library, &index) {
            return Err(node.unsupported("nested timeline or AudioFile in a Track clip"));
        }
        Ok(object)
    }

    pub(super) fn write_library(&self, w: &mut Writer) {
        if self.library.is_empty() {
            w.empty("soundObjectLibrary", &[]);
            return;
        }
        w.open("soundObjectLibrary", &[]);
        for (id, o) in &self.library {
            o.write(w, Some(id));
        }
        w.close("soundObjectLibrary");
    }

    pub(super) fn write_processor_map(&self, w: &mut Writer) {
        Chain::write_map(&self.presets, w)
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        let mode = match self.mute_solo_mode {
            MuteSoloMode::Event => "event",
            MuteSoloMode::Audio => "audio",
        };
        writer.open("score", &[("trackLayerMuteSoloMode", mode)]);
        self.timing.write(writer);
        self.chain.write(writer);
        for group in &self.groups {
            group.write(writer);
        }
        writer.close("score");
    }

    pub(super) fn phrases(&self) -> impl Iterator<Item = (&str, &str)> {
        self.groups
            .iter()
            .flat_map(Group::objects)
            .flat_map(Object::phrases)
    }

    pub(super) fn text(&self) -> &str {
        self.phrases()
            .next()
            .map(|(_, text)| text)
            .unwrap_or_default()
    }

    #[cfg(test)]
    fn phrase_mut(&mut self, index: usize) -> Option<&mut String> {
        self.groups
            .iter_mut()
            .flat_map(Group::objects_mut)
            .flat_map(Object::phrases_mut)
            .nth(index)
    }

    #[cfg(test)]
    pub(super) fn set_text(&mut self, text: String) {
        *self.phrase_mut(0).unwrap() = text;
    }
}

fn read_library(
    root: &Element,
    context: &TimeContext,
    aliases: &mut HashMap<String, String>,
    warnings: &mut Vec<Issue>,
) -> Result<Vec<(String, Object)>> {
    let Some(node) = root.one("soundObjectLibrary") else {
        return Ok(vec![]);
    };
    node.shape(&[], &["soundObject"], &["soundObject"])?;
    let mut targets = HashMap::new();
    let mut next = 0;
    for (slot, child) in node.children.iter().enumerate() {
        if let Some(id) = child.attr("objRefId") {
            if id.trim().is_empty() || targets.insert(id.to_owned(), slot).is_some() {
                return Err(child.issue(
                    "reference",
                    Some("@objRefId"),
                    Some(id),
                    "Project library ID is empty or duplicated.",
                    "Supply distinct nonempty object IDs.",
                ));
            }
            if let Some(n) = id
                .strip_prefix("lib_")
                .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n < MAX_SAFE_INTEGER - 1)
            {
                next = next.max(n + 1);
            }
        }
    }
    let historical = targets.len() != node.children.len();
    if historical {
        register_ordinals(root, node, &mut targets)?;
    }
    let mut library = Vec::with_capacity(node.children.len());
    for child in &node.children {
        let id = if let Some(id) = child.attr("objRefId") {
            id.to_owned()
        } else {
            loop {
                let candidate = format!("lib_{next}");
                next += 1;
                if !targets.contains_key(&candidate) {
                    break candidate;
                }
            }
        };
        library.push((id, Object::read(child, false, true, context, warnings)?));
    }
    if historical {
        for (source, slot) in targets {
            if node.children[slot].attr("objRefId").is_none() {
                aliases.insert(source, library[slot].0.clone());
            }
        }
    }
    Ok(library)
}

// Electron numbers anonymous definitions by their physical position. Java
// increments only for anonymous definitions and skipped qualified Instances.
// Compare each reference against both readers before assigning any lib_N.
fn register_ordinals(
    root: &Element,
    node: &Element,
    targets: &mut HashMap<String, usize>,
) -> Result<()> {
    for (slot, child) in node.children.iter().enumerate() {
        if child.attr("objRefId").is_none() && targets.insert(slot.to_string(), slot).is_some() {
            return Err(child.issue(
                "reference",
                None,
                Some(&slot.to_string()),
                "Historical library index conflicts with an explicit ID.",
                "Supply explicit nonconflicting library identities.",
            ));
        }
    }
    let mut java = HashMap::new();
    let mut index = 0;
    for (slot, child) in node.children.iter().enumerate() {
        // Java resolves nested Instances while loading this definition,
        // before registering it. A later explicit key can replace an ordinal
        // without changing the object already linked to that nested Instance.
        check_source_refs(child, targets, &java)?;
        let explicit = child.attr("objRefId");
        if child.attr("type") == Some("blue.soundObject.Instance") {
            index += 1;
        } else if let Some(id) = explicit {
            java.insert(id.to_owned(), slot);
        } else {
            java.insert(index.to_string(), slot);
            index += 1;
        }
    }
    for section in ["score", "liveData", "clips"] {
        if let Some(owner) = root.one(section) {
            check_source_refs(owner, targets, &java)?;
        }
    }
    // Keep Electron's complete index for forward references and add aliases
    // that only Java recognizes. Conflicting uses were rejected above.
    for (id, slot) in java {
        targets.entry(id).or_insert(slot);
    }
    Ok(())
}

fn check_source_refs(
    node: &Element,
    targets: &HashMap<String, usize>,
    java: &HashMap<String, usize>,
) -> Result<()> {
    if node.name == "soundObject"
        && matches!(
            node.attr("type"),
            Some("Instance" | "blue.soundObject.Instance")
        )
        && let Some(field) = node.one("soundObjectReference")
        && let Some(id) = field.attr("soundObjectLibraryID")
        && id != "null"
    {
        let (message, recovery) = match (targets.get(id), java.get(id)) {
            (Some(a), Some(b)) if a != b => (
                "Java and Electron resolve this library reference to different definitions.",
                "Assign distinct explicit object IDs and update the ambiguous reference.",
            ),
            (None, None) => (
                "Unresolved library reference.",
                "Use an existing object ID.",
            ),
            _ => return Ok(()),
        };
        return Err(field.issue(
            "reference",
            Some("@soundObjectLibraryID"),
            Some(id),
            message,
            recovery,
        ));
    }
    for child in &node.children {
        check_source_refs(child, targets, java)?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub(super) struct Object {
    basic: SoundObjectFields,
    content: Content,
}
const DEFAULT_AUDIO_FILE_POST_CODE: &str = "\touts\taChannel1, aChannel1";

#[derive(Clone, Debug)]
enum Content {
    Poly(PolyObject),
    Generic(String),
    Instance(String),
    Comment(String),
    EmbeddedCsd(String),
    Audio {
        file: String,
        post: String,
    },
    Pattern(PatternGrid),
    Script {
        kind: &'static str,
        field: &'static str,
        code: String,
        on_load: bool,
    },
    External {
        text: String,
        command: String,
        syntax: String,
    },
    JMask(jmask::JMask),
    Piano(Box<piano::Piano>),
    Lines(Vec<Line>),
    Zak {
        space: i64,
        lines: Vec<(i64, Line)>,
    },
    // Retain the hidden source for thawing and library reference checks.
    // Only the wrapper participates in the active placement tree.
    Frozen {
        channels: Option<i64>,
        file: String,
        original: Option<Box<Object>>,
    },
    Tracker(Box<tracker::Tracker>),
    Machine(Box<machine::Machine>),
}
const MAX_REFERENCE_DEPTH: usize = 64;

impl Object {
    pub(super) fn read_live(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let object = Self::read_live_cell(node, warnings)?;
        object.validate_refs(node, &[], &HashMap::new(), &mut [], 0, false)?;
        Ok(object)
    }

    pub(super) fn read_live_cell(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        // Live cells are not scheduled by the timeline. Preserve authored
        // coordinates even when the host has no active transport.
        let context = TimeContext::new(Default::default()).expect("valid default time context");
        Self::read(node, false, false, &context, warnings)
    }
    pub(super) fn write_live(&self, w: &mut Writer) {
        self.write(w, None)
    }

    fn phrases(&self) -> Box<dyn Iterator<Item = (&str, &str)> + '_> {
        match &self.content {
            Content::Generic(t) => {
                Box::new(std::iter::once((self.basic.name.as_str(), t.as_str())))
            }
            Content::Poly(p) => Box::new(
                p.layers
                    .iter()
                    .flat_map(|l| &l.objects)
                    .flat_map(Self::phrases),
            ),
            _ => Box::new(std::iter::empty()),
        }
    }

    #[cfg(test)]
    fn phrases_mut(&mut self) -> Box<dyn Iterator<Item = &mut String> + '_> {
        match &mut self.content {
            Content::Generic(t) => Box::new(std::iter::once(t)),
            Content::Poly(p) => Box::new(
                p.layers
                    .iter_mut()
                    .flat_map(|l| &mut l.objects)
                    .flat_map(Self::phrases_mut),
            ),
            _ => Box::new(std::iter::empty()),
        }
    }

    fn remap(&mut self, aliases: &HashMap<String, String>) {
        match &mut self.content {
            Content::Frozen {
                original: Some(original),
                ..
            } => original.remap(aliases),
            Content::Instance(id) => {
                if let Some(stable) = aliases.get(id) {
                    id.clone_from(stable);
                }
            }
            Content::Poly(p) => {
                for child in p.layers.iter_mut().flat_map(|l| &mut l.objects) {
                    child.remap(aliases);
                }
            }
            _ => {}
        }
    }

    // Call only after validate_refs has ruled out missing references and cycles.
    // Rust can retain these placements in Score but a launcher payload cannot.
    fn electron_rejects_track_placement(
        &self,
        library: &[(String, Object)],
        ids: &HashMap<&str, usize>,
    ) -> bool {
        let mut target = self;
        while let Content::Instance(id) = &target.content {
            if id == "null" {
                return false;
            }
            let Some(&slot) = ids.get(id.as_str()) else {
                return true;
            };
            target = &library[slot].1;
        }
        matches!(&target.content, Content::Poly(_) | Content::Audio { .. })
    }

    // Cache the maximum expansion depth for each shared target. Zero marks an active visit.
    fn validate_refs(
        &self,
        node: &Element,
        library: &[(String, Object)],
        ids: &HashMap<&str, usize>,
        depth: &mut [Option<usize>],
        level: usize,
        require_bound: bool,
    ) -> Result<usize> {
        if level >= MAX_REFERENCE_DEPTH {
            return Err(node.unsupported("nested references deeper than 64"));
        }
        let mut height = 1;
        match &self.content {
            Content::Frozen {
                original: Some(original),
                ..
            } => {
                // A launcher failure describes the entire clip payload. A Score
                // failure identifies the exact nested reference instead.
                let source = if !require_bound && node.name == "soundObject" {
                    node.one("soundObject").unwrap_or(node)
                } else {
                    node
                };
                height += original.validate_refs(
                    source,
                    library,
                    ids,
                    depth,
                    level + 1,
                    require_bound,
                )?;
            }
            Content::Instance(id) if id == "null" => {
                if require_bound {
                    return Err(node.issue(
                        "value",
                        Some("payload"),
                        node.attr("type"),
                        "A clip Instance must resolve to a definition in this project library.",
                        "Correct the scene, Track address or clip in a Clips-aware editor.",
                    ));
                }
            }
            Content::Instance(id) => {
                let Some(&i) = ids.get(id.as_str()) else {
                    let reference = node.one("soundObjectReference").unwrap_or(node);
                    return Err(reference.issue(
                        "reference",
                        Some("@soundObjectLibraryID"),
                        Some(id),
                        "Unresolved library reference.",
                        "Use an existing object ID.",
                    ));
                };
                match depth[i] {
                    Some(0) => return Err(node.unsupported("cyclic library references")),
                    Some(n) => height += n,
                    None => {
                        depth[i] = Some(0);
                        let n = library[i].1.validate_refs(
                            node,
                            library,
                            ids,
                            depth,
                            level + 1,
                            require_bound,
                        )?;
                        depth[i] = Some(n);
                        height += n;
                    }
                }
            }
            Content::Poly(p) => {
                let mut children = node
                    .many("soundLayer")
                    .flat_map(|layer| layer.many("soundObject"));
                for child in p.layers.iter().flat_map(|l| &l.objects) {
                    height = height.max(
                        1 + child.validate_refs(
                            children.next().unwrap_or(node),
                            library,
                            ids,
                            depth,
                            level + 1,
                            require_bound,
                        )?,
                    )
                }
            }
            _ => {}
        }
        if height > MAX_REFERENCE_DEPTH {
            return Err(node.unsupported("nested references deeper than 64"));
        }
        Ok(height)
    }

    fn read(
        node: &Element,
        root: bool,
        library: bool,
        context: &TimeContext,
        warnings: &mut Vec<Issue>,
    ) -> Result<Self> {
        // The canonical timing fields add two levels below the object,
        // including for empty frozen originals. XML paths count the root.
        if node.path.matches('/').count() + 1 > super::xml::MAX_ELEMENT_DEPTH as usize {
            return Err(node.unsupported("canonical sound object timing exceeds XML depth"));
        }
        let raw = node.attr("type").unwrap_or(if node.name == "polyObject" {
            "PolyObject"
        } else {
            ""
        });
        let kind = match raw {
            "blue.clojure.soundObject.ClojureObject" => "ClojureObject",
            // Match Java's historical class name only, never arbitrary Rhino suffixes.
            "blue.soundObject.RhinoObject" => "JavaScriptObject",
            _ => raw.strip_prefix("blue.soundObject.").unwrap_or(raw),
        };
        if root && kind != "PolyObject" {
            return Err(node.issue(
                "type",
                Some("@type"),
                Some(raw),
                "Score soundObject must be a PolyObject.",
                "Use a supported layer group type.",
            ));
        }
        let (name, behavior, extra): (&str, TimeBehavior, &[&str]) = match kind {
            "PythonObject" => (kind, TimeBehavior::Scale, &["pythonCode"]),
            "JavaScriptObject" => ("javaScriptObject", TimeBehavior::Scale, &["javaScriptCode"]),
            "ClojureObject" => ("(clojure-object)", TimeBehavior::Scale, &["clojureCode"]),
            "External" => (
                kind,
                TimeBehavior::Scale,
                &["text", "commandLine", "syntaxType"],
            ),
            "PolyObject" => (
                "polyObject",
                TimeBehavior::Scale,
                &[
                    "defaultHeightIndex",
                    "heightIndex",
                    "timeState",
                    "soundLayer",
                    "isRoot",
                ],
            ),
            "GenericScore" => (kind, TimeBehavior::Scale, &["score", "scoreText"]),
            "Instance" => ("Instance: ", TimeBehavior::Scale, &["soundObjectReference"]),
            "Comment" => (kind, TimeBehavior::None, &["commentText"]),
            "CSDSoundObject" => ("", TimeBehavior::Scale, &["csdText"]),
            "AudioFile" => (
                "Audio File",
                TimeBehavior::None,
                &["soundFileName", "csoundPostCode"],
            ),
            "JMask" => (
                kind,
                TimeBehavior::Scale,
                &["seedUsed", "seed", "generationMode", "field"],
            ),
            "LineObject" => (kind, TimeBehavior::Scale, &["line"]),
            "ZakLineObject" => (kind, TimeBehavior::Scale, &["zakSpace", "zakline"]),
            "FrozenSoundObject" => (
                "",
                TimeBehavior::None,
                &["numChannels", "frozenWaveFileName", "soundObject"],
            ),
            "TrackerObject" => (
                "Tracker",
                TimeBehavior::Repeat,
                &["duration", "stepsPerBeat", "trackList", "tracks"],
            ),
            "Sound" => (
                kind,
                TimeBehavior::Scale,
                &["instrument", "instrumentText", "comment"],
            ),
            "ObjectBuilder" => (
                kind,
                TimeBehavior::Scale,
                &[
                    "code",
                    "commandLine",
                    "graphicInterface",
                    "presetGroup",
                    "comment",
                    "languageType",
                    "isExternal",
                    "syntaxType",
                ],
            ),
            "Machine" => (
                kind,
                TimeBehavior::Scale,
                &["outputMode", "instrument", "scoreGeneration", "comment"],
            ),
            "PianoRoll" => (kind, TimeBehavior::Repeat, piano::FIELDS),
            "PatternObject" => (
                "Pattern",
                TimeBehavior::Repeat,
                &["beats", "subDivisions", "patterns"],
            ),
            _ => {
                return Err(node.issue(
                    "type",
                    Some("@type"),
                    Some(raw),
                    "Unsupported or missing SoundObject type.",
                    "Use a supported exact type or retain the original in the separate library archive.",
                ));
            }
        };
        let mut fields = BASIC_FIELDS.to_vec();
        fields.extend(placement::START_FIELDS);
        fields.extend(placement::DURATION_FIELDS);
        if matches!(kind, "Comment" | "AudioFile") {
            fields.retain(|f| !matches!(*f, "timeBehavior" | "repeatPoint"));
        }
        fields.extend(extra);
        let mut attrs = vec!["type"];
        if library {
            attrs.push("objRefId");
        }
        if kind == "PolyObject" {
            attrs.extend([
                "name",
                "startTime",
                "duration",
                "timeBehavior",
                "backgroundColor",
                "defaultHeightIndex",
            ]);
        }
        if matches!(kind, "JavaScriptObject" | "PythonObject" | "ClojureObject") {
            attrs.push("onLoadProcessable");
        }
        if kind == "ObjectBuilder" {
            attrs.push("editEnabled");
        }
        let repeated: &[&str] = match kind {
            "PolyObject" => &["soundLayer"],
            "LineObject" => &["line"],
            "ZakLineObject" => &["zakline"],
            // PianoRoll validates the historical two-scale form itself.
            "PianoRoll" => &["pianoNote", "fieldDef", "scale"],
            _ => &[],
        };
        node.shape(&attrs, &fields, repeated)?;
        let mut basic = SoundObjectFields::read(
            node,
            name,
            if kind == "PolyObject" {
                0x666699
            } else {
                0x404040
            },
            behavior,
            context,
        )?;
        let content = match kind {
            "PolyObject" => {
                basic.apply_poly_attributes(node)?;
                if node.bool_or("isRoot", false)? || root {
                    basic.behavior = TimeBehavior::None;
                }
                Content::Poly(PolyObject::read(node, context, warnings)?)
            }
            "GenericScore" => Content::Generic(read_text(node)?),
            "JavaScriptObject" | "PythonObject" | "ClojureObject" => {
                let language = script_editing::ScoreScriptLanguage::from_type(kind)
                    .expect("matched a script object type");
                let code = node.string_or(language.field(), language.default_source())?;
                let on_load = node.attr("onLoadProcessable").is_some()
                    && node.attr_bool("onLoadProcessable")?;
                language.content(code, on_load)
            }
            "External" => Content::External {
                text: node.string_or("text", "")?,
                command: node.string_or("commandLine", "")?,
                syntax: node.string_or("syntaxType", "Python")?,
            },
            "Instance" => {
                let r = node.required("soundObjectReference")?;
                r.shape(&["soundObjectLibraryID"], &[], &[])?;
                Content::Instance(r.require_attr("soundObjectLibraryID")?.into())
            }
            "Comment" => Content::Comment(node.string_or("commentText", "")?),
            "CSDSoundObject" => Content::EmbeddedCsd(node.string_or("csdText", "")?),
            "AudioFile" => Content::Audio {
                file: node.string_or("soundFileName", "")?,
                post: node.string_or("csoundPostCode", DEFAULT_AUDIO_FILE_POST_CODE)?,
            },
            "JMask" => Content::JMask(jmask::JMask::read(node)?),
            "ZakLineObject" => {
                let space = node
                    .one("zakSpace")
                    .map(|v| v.integer(0, i32::MAX.into()))
                    .transpose()?
                    .unwrap_or(0);
                let mut channels = HashSet::new();
                let mut lines = Vec::new();
                for child in node.many("zakline") {
                    let (channel, line) = Line::read_zak(child)?;
                    if !channels.insert(channel) {
                        return Err(child.issue(
                            "conflict",
                            Some("@channel"),
                            None,
                            "Duplicate Zak line channel.",
                            "Use distinct channels.",
                        ));
                    }
                    lines.push((channel, line));
                }
                Content::Zak { space, lines }
            }
            "FrozenSoundObject" => {
                // Electron validates inherited timing fields but the frozen
                // wrapper has fixed playback and never writes a repeat point.
                basic.behavior = TimeBehavior::None;
                basic.repeat = None;
                Content::Frozen {
                    channels: node
                        .one("numChannels")
                        .map(|v| v.integer(1, i32::MAX.into()))
                        .transpose()?,
                    file: node.string_or("frozenWaveFileName", "")?,
                    original: node
                        .one("soundObject")
                        .map(|child| {
                            Self::read(child, false, false, context, warnings).map(Box::new)
                        })
                        .transpose()?,
                }
            }
            "LineObject" => {
                let mut lines = vec![];
                let mut names = HashSet::new();
                for child in node.many("line") {
                    let mut line = Line::read(child)?;
                    if line.name.is_empty()
                        || (child.attr("name").is_none() && child.attr("varName").is_none())
                    {
                        line.name = format!("line{}", lines.len());
                    }
                    if !names.insert(line.name.clone()) {
                        return Err(child.issue(
                            "conflict",
                            Some("@name"),
                            None,
                            "Duplicate line name.",
                            "Use distinct line names.",
                        ));
                    }
                    lines.push(line);
                }
                Content::Lines(lines)
            }
            "TrackerObject" => {
                if node.one("repeatPoint").is_none() {
                    basic.repeat = Some(Coordinate::beats(16.0));
                }
                Content::Tracker(Box::new(tracker::Tracker::read(node, warnings)?))
            }
            "Sound" | "ObjectBuilder" => {
                Content::Machine(Box::new(machine::Machine::legacy(node, kind, warnings)?))
            }
            "Machine" => Content::Machine(Box::new(machine::Machine::read(node, warnings)?)),
            "PianoRoll" => {
                if node.one("repeatPoint").is_none() {
                    basic.repeat = Some(Coordinate::beats(4.));
                }
                Content::Piano(Box::new(piano::Piano::read(node, warnings)?))
            }
            "PatternObject" => Content::Pattern(PatternGrid::read(node)?),
            _ => unreachable!(),
        };
        Ok(Self { basic, content })
    }

    pub(super) fn start(&self) -> f64 {
        self.basic.start.beats
    }
    pub(super) fn duration(&self) -> f64 {
        self.basic.duration.beats
    }
    pub(super) fn clip_metadata(&self) -> (&str, i32) {
        (&self.basic.name, self.basic.background_color)
    }

    pub(super) fn swap_clip_name(&mut self, value: String) -> String {
        std::mem::replace(&mut self.basic.name, value)
    }

    pub(super) fn swap_clip_color(&mut self, value: i32) -> i32 {
        std::mem::replace(&mut self.basic.background_color, value)
    }

    fn validate_blue_live_copy(&self) -> std::result::Result<(), super::EditError> {
        super::BlueLiveSoundType::from_kind(self.kind())
            .ok_or(super::EditError::UnsupportedBlueLiveClipboard)?;
        library::edit::ensure_detached(self)
    }

    pub(super) fn blue_live_resource_xml(&self) -> std::result::Result<String, super::EditError> {
        self.validate_blue_live_copy()?;
        let mut writer = Writer::for_effect_transfer();
        self.write_live(&mut writer);
        Ok(writer.finish())
    }

    pub(super) fn copy_for_blue_live(&self) -> std::result::Result<Self, super::EditError> {
        self.validate_blue_live_copy()?;
        let mut copy = self.clone();
        copy.basic.start = Coordinate::beats(0.);
        Ok(copy)
    }

    pub(super) fn copy_live_generic(&self) -> Option<Self> {
        self.clip_score_text()?;
        let mut copy = self.clone();
        copy.basic.start = Coordinate::beats(0.);
        Some(copy)
    }

    pub(super) fn live_script_text(&self) -> Option<&str> {
        match &self.content {
            Content::Script { code, .. } => Some(code),
            _ => None,
        }
    }

    pub(super) fn live_script_text_mut(&mut self) -> Option<&mut String> {
        match &mut self.content {
            Content::Script { code, .. } => Some(code),
            _ => None,
        }
    }

    pub(super) fn literal_machine_clip(&self) -> bool {
        matches!(&self.content,Content::Machine(m) if m.literal_score())
    }

    // Only the bin command may edit literal Machine notes. The GenericScore
    // helpers also serve Blue Live and Score transfer identity selection.
    pub(super) fn bin_text(&self) -> Option<&str> {
        match &self.content {
            Content::Machine(m) if m.literal_score() => Some(&m.notes),
            _ => self.clip_score_text(),
        }
    }

    pub(super) fn bin_text_mut(&mut self) -> Option<&mut String> {
        match &mut self.content {
            Content::Machine(m) if m.literal_score() => Some(&mut m.notes),
            Content::Generic(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn clip_score_text(&self) -> Option<&str> {
        match &self.content {
            Content::Generic(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn clip_score_text_mut(&mut self) -> Option<&mut String> {
        match &mut self.content {
            Content::Generic(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn kind(&self) -> &'static str {
        match self.content {
            Content::Generic(_) => GENERIC_SCORE,
            Content::Script { kind, .. } => kind,
            Content::External { .. } => "blue.soundObject.External",
            Content::Poly(_) => POLY_OBJECT,
            Content::Instance(_) => "blue.soundObject.Instance",
            Content::Audio { .. } => "blue.soundObject.AudioFile",
            Content::Comment(_) => "blue.soundObject.Comment",
            Content::EmbeddedCsd(_) => "CSDSoundObject",
            Content::JMask(_) => "blue.soundObject.JMask",
            Content::Lines(_) => "blue.soundObject.LineObject",
            Content::Zak { .. } => "blue.soundObject.ZakLineObject",
            Content::Frozen { .. } => "blue.soundObject.FrozenSoundObject",
            Content::Tracker(_) => "blue.soundObject.TrackerObject",
            Content::Machine(_) => "blue.soundObject.Machine",
            Content::Piano(_) => "blue.soundObject.PianoRoll",
            Content::Pattern(_) => "blue.soundObject.PatternObject",
        }
    }
    fn write(&self, w: &mut Writer, id: Option<&str>) {
        let mut attrs = vec![("type", self.kind())];
        if let Content::Script { on_load, .. } = self.content {
            attrs.push(("onLoadProcessable", if on_load { "true" } else { "false" }));
        }
        if let Some(id) = id {
            attrs.push(("objRefId", id));
        }
        w.open("soundObject", &attrs);
        self.basic.write(
            w,
            !matches!(
                self.content,
                Content::Audio { .. } | Content::Comment(_) | Content::Frozen { .. }
            ),
        );
        match &self.content {
            Content::Generic(t) => w.leaf("score", t),
            Content::Script { field, code, .. } => w.leaf(field, code),
            Content::External {
                text,
                command,
                syntax,
            } => {
                w.leaf("text", text);
                w.leaf("commandLine", command);
                w.leaf("syntaxType", syntax);
            }
            Content::Poly(p) => {
                w.leaf("defaultHeightIndex", p.default_height_index);
                p.time_state.write(w);
                for l in &p.layers {
                    l.write(w);
                }
            }
            Content::Instance(id) => {
                w.empty("soundObjectReference", &[("soundObjectLibraryID", id)])
            }
            Content::Audio { file, post } => {
                w.leaf("soundFileName", file);
                w.leaf("csoundPostCode", post);
            }
            Content::Comment(t) => w.leaf("commentText", t),
            Content::EmbeddedCsd(text) => w.leaf("csdText", text),
            Content::JMask(m) => m.write(w),
            Content::Lines(lines) => {
                for (index, line) in lines.iter().enumerate() {
                    line.write(w, index);
                }
            }
            Content::Zak { space, lines } => {
                w.leaf("zakSpace", space);
                for (channel, line) in lines {
                    line.write_zak(w, *channel);
                }
            }
            Content::Frozen {
                channels,
                file,
                original,
            } => {
                if let Some(channels) = channels {
                    w.leaf("numChannels", channels);
                }
                w.leaf("frozenWaveFileName", file);
                if let Some(original) = original {
                    original.write(w, None);
                }
            }
            Content::Tracker(t) => t.write(w),
            Content::Machine(m) => m.write(w),
            Content::Piano(p) => p.write(w),
            Content::Pattern(p) => p.write(w),
        }
        w.close("soundObject");
    }
}
#[derive(Clone, Debug)]
struct PolyObject {
    default_height_index: i64,
    time_state: TimeState,
    layers: Vec<SoundLayer>,
    audition: AuditionTiming,
}

/// Disposable audition metadata. Authored timing and XML stay independent.
#[derive(Clone, Copy, Debug, Default)]
struct AuditionTiming {
    /// Original child span in local beats before pruning a transformed group.
    source_span: Option<f64>,
    /// End including an overhang, in the parent layer's beats.
    render_end: Option<f64>,
}

impl PolyObject {
    fn read(node: &Element, context: &TimeContext, warnings: &mut Vec<Issue>) -> Result<Self> {
        let default = node.one("defaultHeightIndex");
        let child = default
            .map(|field| field.integer(0, i32::MAX.into()))
            .transpose()?;
        let attr = node
            .attr("defaultHeightIndex")
            .map(|_| node.attr_int("defaultHeightIndex", 0, i32::MAX.into()))
            .transpose()?;
        if let (Some(field), Some(a), Some(b)) = (default, child, attr)
            && a != b
        {
            return Err(field.issue(
                "conflict",
                Some("defaultHeightIndex"),
                None,
                "PolyObject attribute and child aliases disagree.",
                "Make both forms agree.",
            ));
        }
        let current = child.or(attr);
        let shared = node
            .one("heightIndex")
            .map(Self::shared_height)
            .transpose()?;
        if let (Some(old), Some(new)) = (shared, current)
            && new != old
        {
            return Err(default.unwrap_or(node).issue(
                "conflict",
                Some("defaultHeightIndex"),
                None,
                "Historical and current PolyObject default heights disagree.",
                "Keep one matching height representation.",
            ));
        }
        let time_state = TimeState::read(node.one("timeState"))?;
        let mut layers = Vec::new();
        for field in node.many("soundLayer") {
            let mut layer = SoundLayer::read(field, context, warnings)?;
            if let Some(height) = shared {
                if let Some(value) = field.attr("heightIndex")
                    && layer.height_index != height
                {
                    return Err(field.issue(
                        "conflict",
                        Some("@heightIndex"),
                        Some(value),
                        "Historical shared height conflicts with a current layer height.",
                        "Keep one matching height representation.",
                    ));
                }
                layer.height_index = height;
            }
            layers.push(layer);
        }
        Ok(Self {
            default_height_index: shared.or(current).unwrap_or(0),
            time_state,
            layers,
            audition: Default::default(),
        })
    }

    fn shared_height(field: &Element) -> Result<i64> {
        field.validate(&["version"], &[], &[], true)?;
        let version = field.attr("version");
        if let Some(value) = version
            && value != "2"
        {
            return Err(field.issue(
                "value",
                Some("@version"),
                Some(value),
                "Unsupported historical PolyObject heightIndex version.",
                "Use a versionless legacy height or version 2 current index.",
            ));
        }
        let index = field.parse_int(&field.content, "#text", i32::MIN.into(), i32::MAX.into())?;
        // Older Java files stored the layer count one higher. Version 2 uses zero-based indices.
        if version.is_none() {
            Ok((index - 1).max(0))
        } else if index >= 0 {
            Ok(index)
        } else {
            Err(field.issue(
                "value",
                Some("#text"),
                Some(&index.to_string()),
                "Historical PolyObject height index must resolve to a nonnegative value.",
                "Use a valid nonnegative height index.",
            ))
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct SoundLayer {
    id: Option<String>,
    pub(super) name: String,
    muted: bool,
    solo: bool,
    height_index: i64,
    custom_height: Option<i64>,
    background_color: i64,
    chain: Chain,
    objects: Vec<Object>,
    automation_ids: Vec<String>,
    automation_selection: i64,
    pub(super) instrument: Option<Box<GenericInstrument>>,
    // Track-only entries, each positioned by the number of preceding SoundObjects.
    audio: Vec<(usize, super::audio_clip::AudioClip)>,
}

impl SoundLayer {
    pub(super) fn instrument_label(&self) -> Option<String> {
        self.instrument.as_ref().map(|voice| {
            match voice.name.trim() {
                "" => voice.kind.rsplit('.').next().unwrap_or(voice.kind),
                name => name,
            }
            .to_owned()
        })
    }

    fn read(node: &Element, context: &TimeContext, warnings: &mut Vec<Issue>) -> Result<Self> {
        let mut attrs = vec![
            "name",
            "muted",
            "solo",
            "heightIndex",
            "customHeight",
            "automationSelectedIndex",
        ];
        let id = if node.name == "track" {
            attrs.push("uniqueId");
            Some(node.require_attr("uniqueId")?.to_owned())
        } else {
            None
        };
        let mut fields = vec!["backgroundColor", PROCESSORS, "soundObject", "parameterId"];
        if id.is_some() {
            fields.extend(["instrument", "audioClip"]);
        }
        node.shape(
            &attrs,
            &fields,
            &["parameterId", "soundObject", "audioClip"],
        )?;
        let mut objects = vec![];
        let mut audio = vec![];
        for child in &node.children {
            match child.name.as_str() {
                "soundObject" => {
                    objects.push(Object::read(child, false, false, context, warnings)?)
                }
                "audioClip" => {
                    audio.push((objects.len(), super::audio_clip::AudioClip::read(child)?))
                }
                _ => {}
            }
        }
        let mut seen = HashSet::new();
        let mut automation_ids = Vec::new();
        for field in node.many("parameterId") {
            let id = field.text()?;
            if id.trim().is_empty() || !seen.insert(id) {
                return Err(field.issue(
                    "reference",
                    None,
                    Some(id),
                    "Automation IDs must be nonempty and unique.",
                    "Supply distinct parameter IDs.",
                ));
            }
            automation_ids.push(id.to_owned());
        }
        // Layer automation stores display references. The actual curves live on
        // their instrument or mixer parameters. Selection addresses the sorted list.
        automation::sort_ids(&mut automation_ids);
        let automation_selection = node
            .attr("automationSelectedIndex")
            .map(|_| node.attr_int("automationSelectedIndex", -1, MAX_SAFE_INTEGER))
            .transpose()?
            .unwrap_or(0)
            .min(automation_ids.len() as i64 - 1);

        Ok(Self {
            automation_ids,
            automation_selection,
            id,
            name: node.attr("name").unwrap_or_default().to_owned(),
            muted: node
                .attr("muted")
                .map(|_| node.attr_bool("muted"))
                .transpose()?
                .unwrap_or(false),
            solo: node
                .attr("solo")
                .map(|_| node.attr_bool("solo"))
                .transpose()?
                .unwrap_or(false),
            height_index: node
                .attr("heightIndex")
                .map(|_| node.attr_int("heightIndex", 0, i64::from(i32::MAX)))
                .transpose()?
                .unwrap_or(0),
            custom_height: node
                .attr("customHeight")
                .map(|_| node.attr_int("customHeight", 22, 660))
                .transpose()?,
            background_color: node
                .one("backgroundColor")
                .map(|field| field.integer(i64::from(i32::MIN), i64::from(i32::MAX)))
                .transpose()?
                .unwrap_or(-12566464),
            chain: Chain::read(node)?,
            objects,
            instrument: None,
            audio,
        })
    }

    fn write(&self, writer: &mut Writer) {
        let height_index = self.height_index.to_string();
        let custom_height = self.custom_height.map(|height| height.to_string());
        let mut attrs = vec![
            ("name", self.name.as_str()),
            ("muted", if self.muted { "true" } else { "false" }),
            ("solo", if self.solo { "true" } else { "false" }),
            ("heightIndex", height_index.as_str()),
        ];
        if let Some(height) = &custom_height {
            attrs.push(("customHeight", height));
        }
        let tag = if let Some(id) = &self.id {
            attrs.push(("uniqueId", id));
            "track"
        } else {
            "soundLayer"
        };
        let selected = self.automation_selection.to_string();
        attrs.push(("automationSelectedIndex", &selected));
        writer.open(tag, &attrs);
        writer.leaf("backgroundColor", self.background_color);
        self.chain.write(writer);
        if let Some(instrument) = &self.instrument {
            instrument.write(writer);
        }
        let mut audio = self.audio.iter().peekable();
        for (i, o) in self.objects.iter().enumerate() {
            while let Some((_, clip)) = audio.next_if(|(before, _)| *before == i) {
                clip.write(writer);
            }
            o.write(writer, None);
        }
        for (_, clip) in audio {
            clip.write(writer);
        }
        for id in &self.automation_ids {
            writer.leaf("parameterId", id);
        }
        writer.close(tag);
    }
}

fn read_text(node: &Element) -> Result<String> {
    let current = node.one("score").map(Element::text).transpose()?;
    let alias = node.one("scoreText");
    let legacy = alias.map(Element::text).transpose()?;
    if let (Some(current), Some(legacy), Some(alias)) = (current, legacy, alias)
        && current != legacy
    {
        return Err(alias.issue(
            "conflict",
            None,
            None,
            "Score text aliases disagree.",
            "Keep one consistent score text.",
        ));
    }
    Ok(current
        .or(legacy)
        .unwrap_or(DEFAULT_GENERIC_SCORE)
        .to_owned())
}
