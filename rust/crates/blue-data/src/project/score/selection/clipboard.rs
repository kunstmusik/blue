use super::{
    Score, Surface, clipboard_fields, layer_path, named, require_destination, resolve_selection,
};
use crate::project::{
    EditError, ProjectDocument,
    editing::identity::{IdentityIndex, NodeId},
    score::{
        GENERIC_SCORE, Object,
        placement::{
            Coordinate,
            edit::{checked_end, coordinate_for_beat},
        },
    },
    xml::{Element, Writer},
};

clipboard_fields!(ScoreClipboard { entries: Vec<ScoreClipboardEntry> });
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
        for source in &sources {
            let object = score.generic_object(&source.path)?;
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
                let mut writer = Writer::default();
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
        Ok(ScoreClipboard { entries })
    }
}

impl ScoreClipboard {
    pub(super) fn prepare_paste(
        &self,
        score: &Score,
        index: &IdentityIndex,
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
            let object = entry.phrase(score, start)?;
            if !score.accepts_phrase_depth(&path, object.basic.chain.phrase_xml_depth()) {
                return Err(EditError::LayerXmlLimit);
            }
            copies.push((destination, object));
        }
        Ok(copies)
    }
}

impl ScoreClipboardEntry {
    fn phrase(&self, score: &Score, anchor: f64) -> Result<Object, EditError> {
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
        if node.name != "soundObject" || node.attr("type") != Some(GENERIC_SCORE) {
            return Err(invalid);
        }
        // The project loader can fill legacy defaults. The detached format
        // requires the singleton fields that the clipboard writer supplies.
        let fields = [
            "startTime",
            "subjectiveDuration",
            "name",
            "backgroundColor",
            "timeBehavior",
            "repeatPoint",
            "noteProcessorChain",
            "score",
        ];
        node.shape(&["type"], &fields, &[]).map_err(|_| invalid)?;
        if node.children.len() != fields.len()
            || ["startTime", "subjectiveDuration"]
                .iter()
                .any(|field| node.one(field).and_then(|field| field.attr("type")) != Some("BEATS"))
        {
            return Err(invalid);
        }
        let context = &score.context;
        let mut warnings = Vec::new();
        let mut object =
            Object::read(&node, false, false, context, &mut warnings).map_err(|_| invalid)?;
        if !warnings.is_empty()
            || object.basic.start != Coordinate::beats(self.start_offset)
            || object.basic.duration != Coordinate::beats(self.duration_beats)
        {
            return Err(invalid);
        }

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
