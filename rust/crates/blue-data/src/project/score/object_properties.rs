//! Reversible edits to shared properties of placed scores and groups.
use super::{
    Content, Object,
    layers::opaque_color,
    nodes::ScoreNodeMut,
    placement::{
        Coordinate, SoundObjectFields, TimeBehavior,
        edit::{checked_end, coordinate_for_beat},
    },
};
use crate::project::{
    ChangeKind, EditError, ObjectTimeBase, ProjectDocument,
    operation::{named, named_patch},
    valid_text,
};
use crate::time::TimeContext;
use serde::{Deserialize, Deserializer, Serialize};
use std::{mem, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ObjectPropertiesKind {
    GenericScore,
    PolyObject,
    PatternObject,
    PianoRoll,
    Comment,
    AudioFile,
    External,
    LineObject,
    ZakLineObject,
    JMask,
    TrackerObject,
    Machine,
    PythonObject,
    JavaScriptObject,
    ClojureObject,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectTime {
    pub beats: f64,
    pub time_base: ObjectTimeBase,
}

impl From<Coordinate> for ObjectTime {
    fn from(coordinate: Coordinate) -> Self {
        Self {
            beats: coordinate.beats,
            time_base: coordinate.authored.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectProperties {
    pub id: String,
    pub kind: ObjectPropertiesKind,
    pub name: String,
    pub background_color: i32,
    pub start: ObjectTime,
    pub duration: ObjectTime,
    pub time_behavior: TimeBehavior,
    pub repeat_point: Option<ObjectTime>,
}

impl ObjectProperties {
    fn new(id: String, kind: ObjectPropertiesKind, fields: &SoundObjectFields) -> Self {
        Self {
            id,
            kind,
            name: fields.name.clone(),
            background_color: opaque_color(i64::from(fields.background_color)),
            start: fields.start.into(),
            duration: fields.duration.into(),
            time_behavior: fields.behavior,
            repeat_point: fields.repeat.map(Into::into),
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ObjectPropertyEdit {
    Rename {
        name: String,
    },
    SetColor {
        color: i64,
    },
    SetStart {
        beats: f64,
        #[serde(deserialize_with = "enum_string")]
        time_base: ObjectTimeBase,
    },
    SetDuration {
        beats: f64,
        #[serde(deserialize_with = "enum_string")]
        time_base: ObjectTimeBase,
    },
    SetTimeBehavior {
        #[serde(deserialize_with = "enum_string")]
        behavior: TimeBehavior,
    },
    #[serde(deserialize_with = "empty_edit")]
    EnableRepeatPoint,
    #[serde(deserialize_with = "empty_edit")]
    DisableRepeatPoint,
    SetRepeatPoint {
        beats: f64,
        #[serde(deserialize_with = "enum_string")]
        time_base: ObjectTimeBase,
    },
}

// The public envelope accepts strings only. Serde also accepts externally
// tagged maps for a derived unit variant unless we narrow this field.
fn enum_string<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    use serde::de::IntoDeserializer;
    T::deserialize(String::deserialize(d)?.into_deserializer())
}

pub(super) fn empty_edit<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {}
    let Fields {} = named(d)?;
    Ok(())
}

impl ObjectPropertyEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Rename { .. } => "Rename Score Object",
            Self::SetColor { .. } => "Set Score Object Color",
            Self::SetStart { .. } => "Set Score Object Start Time",
            Self::SetDuration { .. } => "Set Score Object Duration",
            Self::SetTimeBehavior { .. } => "Set Score Object Time Behavior",
            Self::EnableRepeatPoint => "Enable Score Object Repeat Point",
            Self::DisableRepeatPoint => "Disable Score Object Repeat Point",
            Self::SetRepeatPoint { .. } => "Set Score Object Repeat Point",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct ObjectPropertiesPatch {
    pub document: String,
    pub revision: u32,
    /// The opaque placement ID from the properties projection or keyed timeline.
    pub target: String,
    pub op: ObjectPropertyEdit,
}

named_patch! { ObjectPropertiesPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: ObjectPropertyEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ObjectPropertiesAction {
    Edit(ObjectPropertyEdit),
    Restore(RestoredProperty),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct RestoredProperty(ObjectPropertyValue);

#[derive(Retained, Clone, Debug)]
enum ObjectPropertyValue {
    Name(String),
    Color(i32),
    Start(Coordinate),
    Duration(Coordinate),
    Behavior(TimeBehavior),
    Repeat(Option<Coordinate>),
}

impl ProjectDocument {
    pub fn object_properties_patch(
        &self,
        target: String,
        op: ObjectPropertyEdit,
    ) -> ObjectPropertiesPatch {
        ObjectPropertiesPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    pub fn object_properties(&self, target: &str) -> Result<ObjectProperties, EditError> {
        let path = self.object_properties_path(target)?;
        let score = &self.current.as_ref().ok_or(EditError::NoProject)?.score;
        let object = score
            .placed_object(&path)
            .ok_or(EditError::MissingObjectPropertiesTarget)?;
        let kind = properties_kind(object)?;
        Ok(ObjectProperties::new(target.into(), kind, &object.basic))
    }

    pub fn object_properties_targets(&self) -> Vec<ObjectProperties> {
        self.placed_object_targets(|key, object| {
            let kind = properties_kind(object).ok()?;
            Some(ObjectProperties::new(
                key.to_opaque_id(),
                kind,
                &object.basic,
            ))
        })
    }

    fn object_properties_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
        self.placed_object_path(
            target,
            EditError::InvalidObjectPropertiesTarget,
            EditError::MissingObjectPropertiesTarget,
            EditError::PatternPlacement,
        )
    }

    pub(in crate::project) fn swap_object_property(
        &mut self,
        target: &str,
        action: &mut ObjectPropertiesAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.object_properties_path(target)?;
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        let context = Arc::clone(&score.context);
        let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
            return Err(EditError::MissingObjectPropertiesTarget);
        };
        let value = match action {
            ObjectPropertiesAction::Edit(edit) => prepare_object_property(object, edit, &context)?,
            ObjectPropertiesAction::Restore(value) => {
                properties_kind(object)?;
                value.0.clone()
            }
        };
        let Some(inverse) = swap_property(&mut object.basic, value) else {
            return Ok(None);
        };
        *action = ObjectPropertiesAction::Restore(RestoredProperty(inverse));
        Ok(Some(ChangeKind::ObjectProperties))
    }
}

impl Object {
    pub(in crate::project) fn library_properties(&self) -> Option<ObjectProperties> {
        let kind = properties_kind(self).ok()?;
        Some(ObjectProperties::new(String::new(), kind, &self.basic))
    }

    /// Project definitions use the owning clock. Detached user items use
    /// the same default context as the standalone resource reader.
    pub(in crate::project) fn edit_library_properties(
        &mut self,
        edits: &[ObjectPropertyEdit],
        context: Option<&TimeContext>,
    ) -> Result<(), EditError> {
        let default;
        let context = match context {
            Some(clock) => clock,
            None => {
                default = TimeContext::new(Default::default()).expect("valid default time context");
                &default
            }
        };
        for edit in edits {
            let value = prepare_object_property(self, edit, context)?;
            let _ = swap_property(&mut self.basic, value);
        }
        Ok(())
    }
}

fn prepare_object_property(
    object: &Object,
    edit: &ObjectPropertyEdit,
    context: &TimeContext,
) -> Result<ObjectPropertyValue, EditError> {
    let kind = properties_kind(object)?;
    if let ObjectPropertyEdit::SetTimeBehavior { behavior } = edit
        && matches!(
            kind,
            ObjectPropertiesKind::Comment | ObjectPropertiesKind::AudioFile
        )
        && *behavior != TimeBehavior::None
    {
        return Err(EditError::ObjectTimeBehaviorUnavailable);
    }
    prepare_property(&object.basic, edit, context)
}

fn swap_property(
    fields: &mut SoundObjectFields,
    value: ObjectPropertyValue,
) -> Option<ObjectPropertyValue> {
    Some(match value {
        ObjectPropertyValue::Name(value) if fields.name != value => {
            ObjectPropertyValue::Name(mem::replace(&mut fields.name, value))
        }
        ObjectPropertyValue::Color(value) if fields.background_color != value => {
            ObjectPropertyValue::Color(mem::replace(&mut fields.background_color, value))
        }
        ObjectPropertyValue::Start(value) if fields.start != value => {
            ObjectPropertyValue::Start(mem::replace(&mut fields.start, value))
        }
        ObjectPropertyValue::Duration(value) if fields.duration != value => {
            ObjectPropertyValue::Duration(mem::replace(&mut fields.duration, value))
        }
        ObjectPropertyValue::Behavior(value) if fields.behavior != value => {
            ObjectPropertyValue::Behavior(mem::replace(&mut fields.behavior, value))
        }
        ObjectPropertyValue::Repeat(value) if fields.repeat != value => {
            ObjectPropertyValue::Repeat(mem::replace(&mut fields.repeat, value))
        }
        _ => return None,
    })
}

pub(super) fn properties_kind(object: &Object) -> Result<ObjectPropertiesKind, EditError> {
    match object.content {
        Content::Generic(_) => Ok(ObjectPropertiesKind::GenericScore),
        Content::Poly(_) => Ok(ObjectPropertiesKind::PolyObject),
        Content::Pattern(_) => Ok(ObjectPropertiesKind::PatternObject),
        Content::Piano(_) => Ok(ObjectPropertiesKind::PianoRoll),
        Content::Comment(_) => Ok(ObjectPropertiesKind::Comment),
        Content::Audio { .. } => Ok(ObjectPropertiesKind::AudioFile),
        Content::External { .. } => Ok(ObjectPropertiesKind::External),
        Content::Lines(_) => Ok(ObjectPropertiesKind::LineObject),
        Content::Zak { .. } => Ok(ObjectPropertiesKind::ZakLineObject),
        Content::JMask(_) => Ok(ObjectPropertiesKind::JMask),
        Content::Tracker(_) => Ok(ObjectPropertiesKind::TrackerObject),
        Content::Machine(_) => Ok(ObjectPropertiesKind::Machine),
        Content::Script { kind, .. } => {
            use super::script_editing::ScoreScriptLanguage;
            match ScoreScriptLanguage::from_type(kind) {
                Some(ScoreScriptLanguage::Python) => Ok(ObjectPropertiesKind::PythonObject),
                Some(ScoreScriptLanguage::JavaScript) => Ok(ObjectPropertiesKind::JavaScriptObject),
                Some(ScoreScriptLanguage::Clojure) => Ok(ObjectPropertiesKind::ClojureObject),
                None => Err(EditError::UnsupportedObjectProperties),
            }
        }
        _ => Err(EditError::UnsupportedObjectProperties),
    }
}

fn prepare_property(
    fields: &SoundObjectFields,
    edit: &ObjectPropertyEdit,
    context: &TimeContext,
) -> Result<ObjectPropertyValue, EditError> {
    use ObjectPropertyEdit as Edit;
    use ObjectPropertyValue as Value;
    Ok(match edit {
        Edit::Rename { name } => {
            if !valid_text(name) {
                return Err(EditError::InvalidProjectText);
            }
            Value::Name(name.clone())
        }
        Edit::SetColor { color } => {
            if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(color) {
                return Err(EditError::InvalidObjectColor);
            }
            let previous = fields.background_color;
            let color = opaque_color(*color);
            Value::Color(if color == opaque_color(i64::from(previous)) {
                previous
            } else {
                color
            })
        }
        Edit::SetStart { beats, time_base } => {
            let start = edit_coordinate(Some(fields.start), *beats, *time_base, false, context)?;
            if start != fields.start {
                checked_end(start.beats, fields.duration.beats, context)?;
            }
            Value::Start(start)
        }
        Edit::SetDuration { beats, time_base } => {
            let duration =
                edit_coordinate(Some(fields.duration), *beats, *time_base, true, context)?;
            if duration != fields.duration {
                checked_end(fields.start.beats, duration.beats, context)?;
            }
            Value::Duration(duration)
        }
        Edit::SetTimeBehavior {
            behavior: TimeBehavior::NotSupported,
        } => return Err(EditError::ObjectTimeBehaviorUnavailable),
        Edit::SetTimeBehavior { behavior } => Value::Behavior(*behavior),
        Edit::EnableRepeatPoint | Edit::DisableRepeatPoint | Edit::SetRepeatPoint { .. } => {
            if !matches!(
                fields.behavior,
                TimeBehavior::Repeat | TimeBehavior::RepeatClassic
            ) {
                return Err(EditError::RepeatPointUnavailable);
            }
            let repeat = match edit {
                Edit::EnableRepeatPoint => {
                    if fields.repeat.is_none() && fields.duration.beats <= 0. {
                        return Err(EditError::InvalidObjectTime);
                    }
                    fields.repeat.or(Some(fields.duration))
                }
                Edit::DisableRepeatPoint => None,
                Edit::SetRepeatPoint { beats, .. } if *beats == 0. => None,
                Edit::SetRepeatPoint { beats, time_base } => Some(edit_coordinate(
                    fields.repeat,
                    *beats,
                    *time_base,
                    true,
                    context,
                )?),
                _ => unreachable!("repeat operation"),
            };
            Value::Repeat(repeat)
        }
    })
}

fn edit_coordinate(
    previous: Option<Coordinate>,
    beats: f64,
    time_base: ObjectTimeBase,
    duration: bool,
    context: &TimeContext,
) -> Result<Coordinate, EditError> {
    if !beats.is_finite() || beats < 0. {
        return Err(EditError::InvalidObjectTime);
    }
    if let Some(previous) = previous
        && previous.beats == beats
        && ObjectTimeBase::from(previous.authored) == time_base
    {
        return Ok(previous);
    }
    let coordinate = coordinate_for_beat(time_base.as_str(), beats, duration, context)
        .map_err(|_| EditError::InvalidObjectTime)?;
    if duration && coordinate.beats <= 0. {
        return Err(EditError::InvalidObjectTime);
    }
    Ok(coordinate)
}
