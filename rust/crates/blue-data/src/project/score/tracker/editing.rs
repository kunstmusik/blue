//! The authored tracker grid. Editor-local keyboard settings and the legacy
//! objective duration are independent of this replacement.
use super::{Column, ColumnType, Grid, Note, Track, Tracker};
use crate::project::{
    EditError, MidiInputScale,
    operation::{named, named_list, string_enum},
    valid_text,
    xml::MAX_NODES,
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackerContent {
    pub steps_per_beat: u32,
    pub steps: u32,
    #[serde(deserialize_with = "named_list")]
    pub tracks: Vec<TrackerTrack>,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackerTrack {
    pub name: String,
    pub instrument_id: String,
    pub note_template: String,
    #[serde(deserialize_with = "named_list")]
    pub columns: Vec<TrackerColumn>,
    #[serde(deserialize_with = "named_list")]
    pub notes: Vec<TrackerRow>,
}

#[derive(Retained, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackerRow {
    pub tied: bool,
    pub off: bool,
    pub cells: Vec<String>,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackerColumnKind {
    Pitch,
    BluePitch,
    Midi,
    Text,
    Numeric,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackerColumn {
    pub name: String,
    #[serde(deserialize_with = "string_enum")]
    pub kind: TrackerColumnKind,
    pub range_min: f64,
    pub range_max: f64,
    pub restricted_to_integer: bool,
    pub using_range: bool,
    pub output_frequency: bool,
    #[serde(deserialize_with = "named")]
    pub scale: MidiInputScale,
}

impl Default for TrackerColumn {
    fn default() -> Self {
        Self {
            name: "col".into(),
            kind: TrackerColumnKind::Text,
            range_min: 0.,
            range_max: 0.,
            restricted_to_integer: false,
            using_range: false,
            output_frequency: true,
            scale: MidiInputScale::default(),
        }
    }
}

impl TrackerContent {
    /// Bound rows and cells before any resize allocates them. Canonical
    /// serialization separately accounts for XML text, attributes and nesting.
    pub fn check_growth(&self, steps: u32, add_default: bool) -> Result<(), EditError> {
        let steps = steps as usize;
        let mut size = if add_default {
            steps.saturating_mul(5).saturating_add(2)
        } else {
            0
        };
        for track in &self.tracks {
            size = size.saturating_add(track.columns.len());
            for row in track.notes.iter().take(steps) {
                size = size.saturating_add(3).saturating_add(row.cells.len());
            }
            size = size.saturating_add(
                steps
                    .saturating_sub(track.notes.len())
                    .saturating_mul(3usize.saturating_add(track.columns.len())),
            );
            if size > MAX_NODES as usize {
                return Err(EditError::TrackerGridLimit);
            }
        }
        if size > MAX_NODES as usize {
            return Err(EditError::TrackerGridLimit);
        }
        Ok(())
    }

    pub(in crate::project::score) fn xml_depth(&self) -> usize {
        if self.tracks.iter().any(|track| !track.columns.is_empty()) {
            7
        } else if self.tracks.iter().any(|track| !track.notes.is_empty()) {
            5
        } else if self.tracks.is_empty() {
            2
        } else {
            3
        }
    }
}

impl TrackerTrack {
    /// Bound a column edit before remapping or filling cells. Historical cells
    /// beyond the former column list are retained.
    pub fn check_column_growth(&self, columns: usize) -> Result<(), EditError> {
        let cells_and_rows = self.notes.len().saturating_mul(columns.saturating_add(3));
        let size = self
            .notes
            .iter()
            .fold(columns.saturating_add(cells_and_rows), |size, row| {
                size.saturating_add(row.cells.len().saturating_sub(self.columns.len()))
            });
        if size > MAX_NODES as usize {
            return Err(EditError::TrackerGridLimit);
        }
        Ok(())
    }

    fn previous_track<'a>(&self, index: usize, previous: &'a [Self]) -> Option<&'a Self> {
        let same_slot = previous.get(index);
        if same_slot == Some(self) {
            return same_slot;
        }
        // An exact moved track is
        // unambiguous for validation even when its display name is repeated.
        if let Some(unchanged) = previous.iter().find(|old| *old == self) {
            return Some(unchanged);
        }
        let mut by_name = previous.iter().filter(|old| old.name == self.name);
        by_name
            .next()
            .filter(|_| by_name.next().is_none())
            .or(same_slot)
    }

    /// Electron's default instrument, template, pitch and amplitude fields.
    pub fn authored(steps: u32) -> Result<Self, EditError> {
        // Five element nodes per default row, before their text/whitespace.
        if steps > MAX_NODES / 5 {
            return Err(EditError::TrackerGridLimit);
        }
        Ok(Self {
            name: String::new(),
            instrument_id: "1".into(),
            note_template: super::DEFAULT_NOTE_TEMPLATE.into(),
            columns: vec![
                TrackerColumn {
                    name: "pch".into(),
                    kind: TrackerColumnKind::Pitch,
                    ..Default::default()
                },
                TrackerColumn {
                    name: "db".into(),
                    kind: TrackerColumnKind::Numeric,
                    range_max: 90.,
                    ..Default::default()
                },
            ],
            notes: vec![
                TrackerRow {
                    cells: vec![String::new(); 2],
                    ..Default::default()
                };
                steps as usize
            ],
        })
    }

    fn prepare(
        &self,
        track: usize,
        steps: u32,
        previous: Option<&Self>,
    ) -> Result<Track, EditError> {
        if self.notes.len() != steps as usize {
            return Err(EditError::InvalidTrackerDimensions);
        }
        if [&self.name, &self.instrument_id, &self.note_template]
            .iter()
            .any(|text| !valid_text(text))
        {
            return Err(EditError::InvalidProjectText);
        }
        let old_count = previous.map_or(0, |old| old.columns.len());
        // An imported reversed range can change slots when columns are
        // reordered or removed. Consume each historical allowance at most once.
        let mut historical = std::collections::HashMap::new();
        for range in previous
            .into_iter()
            .flat_map(|t| &t.columns)
            .filter_map(TrackerColumn::legacy_range)
        {
            *historical.entry(range).or_insert(0usize) += 1;
        }
        let columns: Vec<_> = self
            .columns
            .iter()
            .map(|column| {
                if let Some(range) = column.legacy_range() {
                    let count = historical
                        .get_mut(&range)
                        .ok_or(EditError::InvalidTrackerColumn)?;
                    *count = count
                        .checked_sub(1)
                        .ok_or(EditError::InvalidTrackerColumn)?;
                }
                column.prepare()
            })
            .collect::<Result<_, _>>()?;
        let notes = self
            .notes
            .iter()
            .enumerate()
            .map(|(step, row)| {
                let before = previous.and_then(|old| old.notes.get(step));
                // Preserve an existing underfull or surplus row. A column change
                // can carry the old count difference or repair it explicitly.
                if row.cells.len() != columns.len()
                    && before.is_none_or(|old| {
                        old.cells.len() + columns.len() != row.cells.len() + old_count
                    })
                    && previous.is_none_or(|old| {
                        old.columns.len() != columns.len() || !old.notes.contains(row)
                    })
                {
                    return Err(EditError::InvalidTrackerDimensions);
                }
                for (index, text) in row.cells.iter().enumerate() {
                    if !valid_text(text) {
                        return Err(EditError::InvalidProjectText);
                    }
                    if let Some(column) = columns.get(index) {
                        column
                            .check_cell(text)
                            .map_err(|_| EditError::InvalidTrackerCell {
                                track,
                                step,
                                column: index,
                            })?;
                    }
                }
                Ok(Note {
                    tied: row.tied,
                    off: row.off,
                    cells: row.cells.clone(),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Track {
            name: self.name.clone(),
            template: self.note_template.clone(),
            instrument: self.instrument_id.clone(),
            columns,
            notes,
        })
    }
}

impl From<&Column> for TrackerColumn {
    fn from(column: &Column) -> Self {
        Self {
            name: column.name.clone(),
            kind: match column.kind {
                ColumnType::Pitch => TrackerColumnKind::Pitch,
                ColumnType::BluePitch => TrackerColumnKind::BluePitch,
                ColumnType::Midi => TrackerColumnKind::Midi,
                ColumnType::Text => TrackerColumnKind::Text,
                ColumnType::Numeric => TrackerColumnKind::Numeric,
            },
            range_min: column.min,
            range_max: column.max,
            restricted_to_integer: column.integer,
            using_range: column.ranged,
            output_frequency: column.frequency,
            scale: column.scale.clone().into(),
        }
    }
}

impl TrackerColumn {
    fn legacy_range(&self) -> Option<(u64, u64)> {
        (self.using_range && self.range_min > self.range_max)
            .then_some((self.range_min.to_bits(), self.range_max.to_bits()))
    }

    fn prepare(&self) -> Result<Column, EditError> {
        if !valid_text(&self.name) || !valid_text(&self.scale.name) {
            return Err(EditError::InvalidProjectText);
        }
        let positive = |value: f64| value.is_finite() && value > 0.;
        let valid_scale = positive(self.scale.base_frequency)
            && positive(self.scale.octave)
            && !self.scale.ratios.is_empty()
            && self.scale.ratios.iter().copied().all(positive);
        if !self.range_min.is_finite() || !self.range_max.is_finite() || !valid_scale {
            return Err(EditError::InvalidTrackerColumn);
        }
        Ok(Column {
            name: self.name.clone(),
            kind: match self.kind {
                TrackerColumnKind::Pitch => ColumnType::Pitch,
                TrackerColumnKind::BluePitch => ColumnType::BluePitch,
                TrackerColumnKind::Midi => ColumnType::Midi,
                TrackerColumnKind::Text => ColumnType::Text,
                TrackerColumnKind::Numeric => ColumnType::Numeric,
            },
            min: self.range_min,
            max: self.range_max,
            integer: self.restricted_to_integer,
            ranged: self.using_range,
            frequency: self.output_frequency,
            scale: self.scale.clone().into(),
        })
    }
}

impl Tracker {
    pub(in crate::project::score) fn authored() -> Self {
        Self {
            steps_per_beat: 4,
            duration: None,
            grid: Grid {
                steps: 64,
                tracks: Vec::new(),
            },
        }
    }

    pub(in crate::project::score) fn editor_content(&self) -> TrackerContent {
        TrackerContent {
            steps_per_beat: self.steps_per_beat as u32,
            steps: self.grid.steps as u32,
            tracks: self
                .grid
                .tracks
                .iter()
                .map(|track| TrackerTrack {
                    name: track.name.clone(),
                    note_template: track.template.clone(),
                    instrument_id: track.instrument.clone(),
                    columns: track.columns.iter().map(TrackerColumn::from).collect(),
                    notes: track
                        .notes
                        .iter()
                        .map(|note| TrackerRow {
                            tied: note.tied,
                            off: note.off,
                            cells: note.cells.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    pub(in crate::project::score) fn prepare_editor_content(
        &self,
        content: &TrackerContent,
        previous: &TrackerContent,
    ) -> Result<Self, EditError> {
        if content.steps > i32::MAX as u32
            || content.steps_per_beat == 0
            || content.steps_per_beat > i32::MAX as u32
        {
            return Err(EditError::InvalidTrackerDimensions);
        }
        content.check_growth(content.steps, false)?;
        let tracks = content
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                track.prepare(
                    index,
                    content.steps,
                    track.previous_track(index, &previous.tracks),
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            steps_per_beat: i64::from(content.steps_per_beat),
            duration: self.duration,
            grid: Grid {
                steps: i64::from(content.steps),
                tracks,
            },
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_legacy_track_cannot_allocate_a_giant_grid() {
        let mut grid = Tracker::authored().editor_content();
        let mut track = TrackerTrack::authored(1).unwrap();
        track.columns.resize(2000, TrackerColumn::default());
        grid.tracks.push(track);
        assert_eq!(
            grid.check_growth(2048, false),
            Err(EditError::TrackerGridLimit)
        );
    }
    #[test]
    fn column_growth_budgets_historical_cells_before_remapping() {
        let mut track = TrackerTrack::authored(1).unwrap();
        // One column definition and one cell per column, plus three row nodes.
        let width = (MAX_NODES as usize - 3) / 2;
        assert!(track.check_column_growth(width).is_ok());
        assert_eq!(
            track.check_column_growth(width + 1),
            Err(EditError::TrackerGridLimit)
        );
        track.notes[0]
            .cells
            .extend(["old".into(), "surplus".into()]);
        assert_eq!(
            track.check_column_growth(width),
            Err(EditError::TrackerGridLimit)
        );
        assert_eq!(
            track.check_column_growth(usize::MAX),
            Err(EditError::TrackerGridLimit)
        );
    }

    #[test]
    fn moving_a_column_carries_a_historical_range_only_once() {
        let mut original = TrackerTrack::authored(1).unwrap();
        original.columns[1].using_range = true;
        original.columns[1].range_min = 10.;
        original.columns[1].range_max = 0.;
        let mut moved = original.clone();
        moved.columns.swap(0, 1);
        assert!(moved.prepare(0, 1, Some(&original)).is_ok());
        moved.columns[1] = moved.columns[0].clone();
        assert!(matches!(
            moved.prepare(0, 1, Some(&original)),
            Err(EditError::InvalidTrackerColumn)
        ));
        moved.columns.remove(0);
        moved.notes[0].cells.remove(0);
        assert!(moved.prepare(0, 1, Some(&original)).is_ok());
    }

    #[test]
    fn removing_a_predecessor_keeps_a_legacy_reversed_range() {
        let a = TrackerTrack::authored(1).unwrap();
        let mut b = a.clone();
        b.columns[0].using_range = true;
        b.columns[0].range_min = 10.;
        b.columns[0].range_max = 0.;
        let previous = [a, b.clone()];
        assert!(b.prepare(0, 1, b.previous_track(0, &previous)).is_ok());
        b.columns[0].range_min = 20.;
        assert!(b.prepare(0, 1, b.previous_track(0, &previous)).is_err());
    }
}
