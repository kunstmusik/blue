use super::{
    Score, ScoreNode, ScoreNodeKind, Surface, clipboard_fields, layer_path, library, named,
    require_destination, require_removable, resolve_selection, selection_object,
};
use crate::project::{
    EditError, ProjectDocument,
    editing::identity::{IdentityIndex, NodeId},
    score::{
        Object,
        placement::{
            Coordinate,
            edit::{checked_end, coordinate_for_beat},
        },
    },
    xml::{Element, Writer},
};

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreClipboard {
    pub entries: Vec<ScoreClipboardEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linked_document: Option<String>,
}
impl<'de> serde::Deserialize<'de> for ScoreClipboard {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            entries: Vec<ScoreClipboardEntry>,
            linked_document: Option<String>,
        }
        let Fields {
            entries,
            linked_document,
        } = named(deserializer)?;
        Ok(Self {
            entries,
            linked_document,
        })
    }
}
clipboard_fields!(ScoreClipboardEntry {
    layer_offset: u32,
    start_offset: f64,
    duration_beats: f64,
    start_time_base: String,
    duration_time_base: String,
    xml: String,
});

impl ProjectDocument {
    /// Copy one visible selection in authored order without retaining project
    /// references or runtime keys. Its first row and earliest start anchor paste.
    pub fn copy_score_selection(&self, targets: &[String]) -> Result<ScoreClipboard, EditError> {
        let score = &self.current.as_ref().ok_or(EditError::NoProject)?.score;
        let (sources, surface) = resolve_selection(
            score,
            &self.identities,
            &self.document,
            targets.iter().map(String::as_str),
        )?;
        let first_row = surface.row(sources[0].layer)?;
        let mut phrases = Vec::with_capacity(sources.len());
        let mut first_beat = f64::INFINITY;
        let mut linked_document = None;
        for source in &sources {
            let object = selection_object(score, &source.path)?;
            require_removable(object)?;
            if library::has_instance(ScoreNode(ScoreNodeKind::Placement(object))) {
                linked_document = Some(self.document.to_string());
            }
            let start = object.basic.start.beats;
            checked_end(start, object.basic.duration.beats, &score.context)?;
            first_beat = first_beat.min(start);
            phrases.push((surface.row(source.layer)? - first_row, object));
        }
        let entries = phrases
            .into_iter()
            .map(|(row, object)| {
                let layer_offset =
                    u32::try_from(row).map_err(|_| EditError::InvalidScoreClipboard)?;
                let start_offset = object.basic.start.beats - first_beat;
                let duration_beats = object.basic.duration.beats;
                let start_time_base = object.basic.start.authoring_base().into();
                let duration_time_base = object.basic.duration.authoring_base().into();

                // Normalize the clipboard geometry to detached beats. The original
                // units travel separately so paste can convert in another context.
                let mut object = object.clone();
                object.basic.start = Coordinate::beats(start_offset);
                object.basic.duration = Coordinate::beats(duration_beats);
                let mut writer = Writer::for_effect_transfer();
                object.write(&mut writer, None);
                Ok(ScoreClipboardEntry {
                    layer_offset,
                    start_offset,
                    duration_beats,
                    start_time_base,
                    duration_time_base,
                    xml: writer.finish(),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(ScoreClipboard {
            entries,
            linked_document,
        })
    }
}

impl ScoreClipboard {
    pub(in crate::project) fn from_live_object(object: &Object) -> Result<Self, EditError> {
        object.validate_blue_live_copy()?;
        require_removable(object)?;
        let duration_beats = object.basic.duration.beats;
        if !duration_beats.is_finite() || duration_beats <= 0. {
            return Err(EditError::InvalidScoreClipboard);
        }
        let start_time_base = object.basic.start.authoring_base().into();
        let duration_time_base = object.basic.duration.authoring_base().into();
        let mut detached = object.clone();
        detached.basic.start = Coordinate::beats(0.);
        detached.basic.duration = Coordinate::beats(duration_beats);
        let mut writer = Writer::for_effect_transfer();
        detached.write(&mut writer, None);
        Ok(Self {
            entries: vec![ScoreClipboardEntry {
                layer_offset: 0,
                start_offset: 0.,
                duration_beats,
                start_time_base,
                duration_time_base,
                xml: writer.finish(),
            }],
            linked_document: None,
        })
    }

    pub(super) fn prepare_paste(
        &self,
        score: &Score,
        index: &IdentityIndex,
        document: &str,
        layer: NodeId,
        start: f64,
    ) -> Result<Vec<(NodeId, Object)>, EditError> {
        if !start.is_finite() || start < 0. {
            return Err(EditError::InvalidPlacementBounds);
        }
        let Some(first) = self.entries.first() else {
            return Err(EditError::EmptyScoreSelection);
        };
        if first.layer_offset != 0 || !self.entries.iter().any(|item| item.start_offset == 0.) {
            return Err(EditError::InvalidScoreClipboard);
        }
        let surface = Surface::for_layer(index, layer)?;
        let base_row = surface.row(layer)?;
        let mut prior_offset = 0;
        let mut copies = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            if entry.layer_offset < prior_offset {
                return Err(EditError::InvalidScoreClipboard);
            }
            prior_offset = entry.layer_offset;
            let destination = base_row
                .checked_add(entry.layer_offset as usize)
                .and_then(|row| surface.layers.get(row))
                .copied()
                .ok_or(EditError::ClipboardLayerOutOfRange)?;
            let path = layer_path(index, destination)?;
            require_destination(score, &path)?;
            let object = entry.phrase(
                score,
                start,
                self.linked_document.as_deref() == Some(document),
            )?;
            library::validate_placement_references(score, &path, &object)?;
            copies.push((destination, object));
        }
        Ok(copies)
    }
}

impl ScoreClipboardEntry {
    pub(super) fn phrase(
        &self,
        score: &Score,
        anchor: f64,
        allow_links: bool,
    ) -> Result<Object, EditError> {
        let invalid = EditError::InvalidScoreClipboard;
        if !self.start_offset.is_finite()
            || self.start_offset < 0.
            || !self.duration_beats.is_finite()
            || self.duration_beats <= 0.
            || !is_base(&self.start_time_base)
            || !is_base(&self.duration_time_base)
        {
            return Err(invalid);
        }
        let node = Element::parse(&self.xml).map_err(|_| invalid)?;
        let context = &score.context;
        let (mut object, _) = library::decode_object(node, context).map_err(|_| invalid)?;
        // Only the complete canonical resource emitted by copy is accepted.
        // Legacy defaults and migration warnings must never hide missing data.
        let mut writer = Writer::for_effect_transfer();
        object.write(&mut writer, None);
        if writer.finish() != self.xml
            || object.basic.start != Coordinate::beats(self.start_offset)
            || object.basic.duration != Coordinate::beats(self.duration_beats)
            || (!allow_links && library::has_instance(ScoreNode(ScoreNodeKind::Placement(&object))))
        {
            return Err(invalid);
        }
        require_removable(&object)?;

        object.basic.start = coordinate_for_beat(
            &self.start_time_base,
            anchor + self.start_offset,
            false,
            context,
        )?;
        object.basic.duration =
            coordinate_for_beat(&self.duration_time_base, self.duration_beats, true, context)?;
        checked_end(
            object.basic.start.beats,
            object.basic.duration.beats,
            context,
        )?;
        Ok(object)
    }
}

fn is_base(base: &str) -> bool {
    matches!(
        base,
        "BEATS" | "SECONDS" | "FRAME" | "TIME" | "BBT" | "BBST" | "BBF"
    )
}
