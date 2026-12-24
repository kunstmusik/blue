//! Revision-bound project settings edits and their compact history payload.
use super::{
    ClojureDependency, ProjectProperties, ProjectPropertiesEdit, Properties, channel_count, named,
    score_sample_rate, valid_block_size, valid_positive_number,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument, operation::named_patch,
    score::timing_geometry::GeometryChange, xml::valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt, mem, sync::Arc};

/// Identifies the property that failed an authoring domain check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectPropertyField {
    Title,
    Author,
    SampleRate,
    Ksmps,
    Channels,
    ZeroDb,
    DiskSampleRate,
    DiskKsmps,
    DiskChannels,
    DiskZeroDb,
    ClojureCoordinates,
    ClojureVersion,
}

impl fmt::Display for ProjectPropertyField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Title => "Project title must fit on a single line",
            Self::Author => "Project author must fit on a single line",
            Self::SampleRate => "Realtime sample rate must be a finite positive number",
            Self::Ksmps => {
                "Realtime ksmps must be a positive integer compatible with the channel count"
            }
            Self::Channels => "Realtime channels must be an integer from 1 to 256",
            Self::ZeroDb => "Realtime 0dBFS must be a finite positive number",
            Self::DiskSampleRate => "Disk sample rate must be a finite positive number",
            Self::DiskKsmps => {
                "Disk ksmps must be a positive integer compatible with the channel count"
            }
            Self::DiskChannels => "Disk channels must be an integer from 1 to 256",
            Self::DiskZeroDb => "Disk 0dBFS must be a finite positive number",
            Self::ClojureCoordinates => {
                "Clojure dependency coordinates must be a group/artifact pair"
            }
            Self::ClojureVersion => {
                "Clojure dependency version must use letters, digits, dots, underscores or hyphens"
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectPropertiesPatch {
    pub document: String,
    pub revision: u32,
    pub edit: Box<ProjectPropertiesEdit>,
}

named_patch! { ProjectPropertiesPatch {
    #[serde(deserialize_with = "named")]
    edit: Box<ProjectPropertiesEdit>,
} }

#[derive(Clone, Debug)]
pub(in crate::project) struct ProjectPropertiesChange {
    fields: Box<ProjectPropertiesEdit>,
    // An inverse may restore an absent plugin after adding the first entry.
    dependencies: Option<Option<Vec<ClojureDependency>>>,
    geometry: Option<GeometryChange>,
}

impl ProjectPropertiesChange {
    /// Only the title, author and notes, none of which is compiled.
    pub(in crate::project) fn is_silent(&self) -> bool {
        let mut rest = (*self.fields).clone();
        (rest.title, rest.author, rest.notes) = (None, None, None);
        self.dependencies.is_none()
            && self.geometry.is_none()
            && rest == ProjectPropertiesEdit::default()
    }

    pub(in crate::project) fn new(mut fields: Box<ProjectPropertiesEdit>) -> Self {
        let dependencies = fields.clojure_dependencies.take().map(Some);
        Self {
            fields,
            dependencies,
            geometry: None,
        }
    }
}

impl ProjectDocument {
    pub fn project_properties(&self) -> Result<ProjectProperties, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        Ok(project.properties.snapshot(project.plugins.clojure.clone()))
    }

    /// The retained Java `diskCommandLine`, which has no editable property.
    pub fn legacy_disk_command(&self) -> &str {
        self.project()
            .map_or("", |project| &project.properties.disk_command)
    }

    pub fn project_properties_patch(&self, edit: ProjectPropertiesEdit) -> ProjectPropertiesPatch {
        ProjectPropertiesPatch {
            document: self.document.clone(),
            revision: self.revision,
            edit: Box::new(edit),
        }
    }

    /// Validate prospective edits before settling multiple independent drafts.
    pub fn validate_project_properties(
        &self,
        patch: &ProjectPropertiesPatch,
    ) -> Result<(), EditError> {
        self.checked_revision(&patch.document, Some(patch.revision))?;
        self.validate_properties(&patch.edit, patch.edit.clojure_dependencies.as_deref())?;
        self.prepare_properties_geometry(&patch.edit)?;
        Ok(())
    }

    fn prepare_properties_geometry(
        &self,
        fields: &ProjectPropertiesEdit,
    ) -> Result<Option<GeometryChange>, EditError> {
        let Some(rate) = &fields.sample_rate else {
            return Ok(None);
        };
        let project = self.project().ok_or(EditError::NoProject)?;
        let rate = score_sample_rate(rate);
        if f64::from(rate) == project.score.context.sample_rate {
            return Ok(None);
        }
        let context = project
            .score
            .timing
            .context(rate)
            .map_err(|_| EditError::TimingCoordinate)?;
        GeometryChange::prepare(project, Arc::new(context), false).map(Some)
    }

    fn validate_properties(
        &self,
        fields: &ProjectPropertiesEdit,
        dependencies: Option<&[ClojureDependency]>,
    ) -> Result<(), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        if !fields.valid_xml() {
            return Err(EditError::InvalidProjectText);
        }
        validate_fields(&project.properties, fields)?;
        if let Some(dependencies) = dependencies {
            validate_dependencies(
                project.plugins.clojure.as_deref().unwrap_or_default(),
                dependencies,
            )?;
        }
        Ok(())
    }

    pub(in crate::project) fn swap_project_properties(
        &mut self,
        change: &mut ProjectPropertiesChange,
        replay: bool,
    ) -> Result<Option<ChangeKind>, EditError> {
        // Undo may restore a previously accepted legacy value outside the
        // authoring domains. Only opaque history can restore such values.
        if !replay {
            self.validate_properties(
                &change.fields,
                change.dependencies.as_ref().and_then(Option::as_deref),
            )?;
            change.geometry = self.prepare_properties_geometry(&change.fields)?;
        }
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let mut changed = change.fields.swap(&mut project.properties);
        if let Some(geometry) = &mut change.geometry {
            geometry.swap(project);
        }
        if let Some(next) = change
            .dependencies
            .take()
            .filter(|next| *next != project.plugins.clojure)
        {
            let previous = mem::replace(&mut project.plugins.clojure, next);
            change.dependencies = Some(previous);
            changed = true;
        }
        Ok(changed.then_some(ChangeKind::ProjectProperties))
    }
}

fn validate_fields(before: &Properties, edit: &ProjectPropertiesEdit) -> Result<(), EditError> {
    use ProjectPropertyField as Field;
    for (previous, next, field, valid) in [
        (
            &before.title,
            &edit.title,
            Field::Title,
            single_line as fn(&str) -> bool,
        ),
        (&before.author, &edit.author, Field::Author, single_line),
        (
            &before.sample_rate,
            &edit.sample_rate,
            Field::SampleRate,
            valid_positive_number,
        ),
        (
            &before.disk_sample_rate,
            &edit.disk_sample_rate,
            Field::DiskSampleRate,
            valid_positive_number,
        ),
        (
            &before.zero_db,
            &edit.zero_db,
            Field::ZeroDb,
            valid_positive_number,
        ),
        (
            &before.disk_zero_db,
            &edit.disk_zero_db,
            Field::DiskZeroDb,
            valid_positive_number,
        ),
    ] {
        if next
            .as_ref()
            .is_some_and(|new| new != previous && !valid(new))
        {
            return Err(EditError::InvalidProjectProperty(field));
        }
    }
    // Enabling a stored scale makes it active even if its text does not change.
    for (enabled, next, scale, proposed, field) in [
        (
            before.use_zero_db,
            edit.use_zero_db,
            &before.zero_db,
            &edit.zero_db,
            Field::ZeroDb,
        ),
        (
            before.disk_use_zero_db,
            edit.disk_use_zero_db,
            &before.disk_zero_db,
            &edit.disk_zero_db,
            Field::DiskZeroDb,
        ),
    ] {
        if !enabled
            && next == Some(true)
            && !valid_positive_number(proposed.as_ref().unwrap_or(scale))
        {
            return Err(EditError::InvalidProjectProperty(field));
        }
    }
    validate_channels(
        &before.channels,
        edit.channels.as_deref(),
        &before.ksmps,
        edit.ksmps.as_deref(),
        Field::Channels,
        Field::Ksmps,
    )?;
    validate_channels(
        &before.disk_channels,
        edit.disk_channels.as_deref(),
        &before.disk_ksmps,
        edit.disk_ksmps.as_deref(),
        Field::DiskChannels,
        Field::DiskKsmps,
    )
}

fn single_line(value: &str) -> bool {
    !value.contains(['\r', '\n'])
}

fn validate_channels(
    before_channels: &str,
    edit_channels: Option<&str>,
    before_block: &str,
    edit_block: Option<&str>,
    channel_field: ProjectPropertyField,
    block_field: ProjectPropertyField,
) -> Result<(), EditError> {
    let changed_channels = edit_channels.filter(|text| *text != before_channels);
    let changed_block = edit_block.filter(|text| *text != before_block);
    let previous_count = channel_count(before_channels);
    let count = if let Some(text) = changed_channels {
        Some(
            channel_count(text)
                .filter(|_| single_line(text))
                .ok_or(EditError::InvalidProjectProperty(channel_field))?,
        )
    } else {
        previous_count
    };
    if let Some(text) = changed_block {
        // An invalid untouched legacy channel count must not prevent repair
        // of ksmps. Once present, a valid pair uses the compiler's exact limit.
        if !valid_block_size(text, count.unwrap_or(1)) {
            return Err(EditError::InvalidProjectProperty(block_field));
        }
    } else if changed_channels.is_some()
        && previous_count.is_some_and(|count| valid_block_size(before_block, count))
        && !valid_block_size(before_block, count.unwrap_or(1))
    {
        return Err(EditError::InvalidProjectProperty(block_field));
    }
    Ok(())
}

fn validate_dependencies(
    previous: &[ClojureDependency],
    next: &[ClojureDependency],
) -> Result<(), EditError> {
    use ProjectPropertyField as Field;
    if next
        .iter()
        .any(|entry| !valid_text(&entry.coordinates) || !valid_text(&entry.version))
    {
        return Err(EditError::InvalidProjectText);
    }
    // The domains follow the Java library loader. Keep existing malformed
    // spellings by multiplicity so moving or editing another field can still
    // preserve them, without allowing new malformed coordinates or versions.
    check_dependency_field(
        previous,
        next,
        |d| &d.coordinates,
        valid_coordinates,
        Field::ClojureCoordinates,
    )?;
    check_dependency_field(
        previous,
        next,
        |d| &d.version,
        valid_token,
        Field::ClojureVersion,
    )
}

fn valid_coordinates(value: &str) -> bool {
    value
        .split_once('/')
        .is_some_and(|(group, artifact)| valid_token(group) && valid_token(artifact))
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn check_dependency_field(
    previous: &[ClojureDependency],
    next: &[ClojureDependency],
    get: fn(&ClojureDependency) -> &str,
    valid: fn(&str) -> bool,
    field: ProjectPropertyField,
) -> Result<(), EditError> {
    let mut retained = HashMap::new();
    for value in previous
        .iter()
        .map(get)
        .filter(|value| !valid(value.trim()))
    {
        *retained.entry(value).or_insert(0usize) += 1;
    }
    for value in next.iter().map(get).filter(|value| !valid(value.trim())) {
        let remaining = retained
            .get_mut(value)
            .filter(|count| **count > 0)
            .ok_or(EditError::InvalidProjectProperty(field))?;
        *remaining -= 1;
    }
    Ok(())
}
