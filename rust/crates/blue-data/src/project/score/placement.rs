//! Authored SoundObject placement, legacy aliases and cached beat resolution.
pub(super) mod edit;
pub(in crate::project) use edit::PlacementAction;
pub use edit::{PlacementEdit, PlacementPatch};

use super::super::coordinate;
use super::{Chain, Element, Result, Writer};
use crate::time::{TimeContext, TimeDuration, TimeInput, TimePosition, TimeValue};
#[derive(Clone, Debug)]
pub(super) struct SoundObjectFields {
    pub(super) name: String,
    pub(super) start: Coordinate,
    pub(super) duration: Coordinate,
    pub(super) background_color: i32,
    pub(super) behavior: TimeBehavior,
    pub(super) repeat: Option<Coordinate>,
    pub(super) chain: Chain,
}

impl SoundObjectFields {
    pub(super) fn read(
        node: &Element,
        name: &str,
        color: i32,
        default_behavior: TimeBehavior,
        context: &TimeContext,
    ) -> Result<Self> {
        let behavior = node
            .one("timeBehavior")
            .map(|field| TimeBehavior::read(field, default_behavior))
            .transpose()?
            .unwrap_or(default_behavior);
        let repeat = if let Some(repeat) = node.one("repeatPoint") {
            if repeat.attr("type").is_some() {
                Some(Coordinate::read(repeat, true, context)?)
            } else {
                let beats = repeat.number()?;
                if beats == -1.0 {
                    None
                } else if beats < 0.0 {
                    return Err(repeat.issue(
                        "value",
                        None,
                        None,
                        "The repeat duration must be nonnegative.",
                        "Supply a nonnegative duration or -1 to disable repeating.",
                    ));
                } else {
                    Some(Coordinate::beats(beats))
                }
            }
        } else {
            None
        };
        Ok(Self {
            name: node
                .one("name")
                .map(Element::text)
                .transpose()?
                .unwrap_or(name)
                .to_owned(),
            start: read_time_alias(node, context, "startTime", "startTimePosition", false, 0.0)?,
            duration: read_time_alias(
                node,
                context,
                "subjectiveDuration",
                "subjectiveDurationTD",
                true,
                4.0,
            )?,
            background_color: node
                .one("backgroundColor")
                .map(|field| field.integer(i64::from(i32::MIN), i64::from(u32::MAX)))
                .transpose()?
                .map_or(color, |value| value as i32),
            behavior,
            repeat,
            chain: Chain::read(node)?,
        })
    }

    pub(super) fn write(&self, writer: &mut Writer, has_behavior: bool) {
        coordinate::write(writer, "startTime", self.start.authored, false);
        coordinate::write(writer, "subjectiveDuration", self.duration.authored, true);
        writer.leaf("name", &self.name);
        writer.leaf("backgroundColor", self.background_color);
        if has_behavior {
            writer.leaf("timeBehavior", self.behavior as i8);
            if let Some(repeat) = self.repeat {
                coordinate::write(writer, "repeatPoint", repeat.authored, true);
            } else {
                writer.leaf("repeatPoint", "-1.0");
            }
        }
        self.chain.write(writer);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TimeBehavior {
    Scale = 0,
    RepeatClassic = 1,
    None = 2,
    Repeat = 3,
}

impl TimeBehavior {
    fn read(node: &Element, default: Self) -> Result<Self> {
        // A frozen wrapper always has fixed timing, including when an older
        // writer explicitly supplied the NOT_SUPPORTED sentinel.
        let unsupported = || {
            if default == Self::None {
                Ok(Self::None)
            } else {
                Err(node.unsupported("the NOT_SUPPORTED time behavior"))
            }
        };
        let behavior = match node.text()? {
            "NOT_SUPPORTED" => return unsupported(),
            "SCALE" => Self::Scale,
            "REPEAT_CLASSIC" => Self::RepeatClassic,
            "NONE" => Self::None,
            "REPEAT" => Self::Repeat,
            _ => match node.integer(-1, 3)? {
                -1 => return unsupported(),
                0 => Self::Scale,
                1 => Self::RepeatClassic,
                2 => Self::None,
                3 => Self::Repeat,
                _ => unreachable!(),
            },
        };
        Ok(behavior)
    }
}

// The immutable timing map belongs to this loaded score. Keep the original
// coordinate for XML and cache its resolved beat value for all render passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Coordinate {
    pub(super) authored: TimeValue,
    pub(super) beats: f64,
}

impl Coordinate {
    pub(super) fn authoring_base(self) -> &'static str {
        crate::project::timing::time_base(self.authored)
    }

    pub(super) fn beats(beats: f64) -> Self {
        Self {
            authored: TimeValue::Beats(beats),
            beats,
        }
    }
    fn read(field: &Element, duration: bool, context: &TimeContext) -> Result<Self> {
        let authored = coordinate::read(field, duration)?;
        Self::from_authored(authored, duration, context).map_err(|msg| {
            field.issue("value", None, None, msg, "Correct the authored coordinate.")
        })
    }

    pub(super) fn from_authored(
        authored: TimeValue,
        duration: bool,
        context: &TimeContext,
    ) -> std::result::Result<Self, &'static str> {
        if let TimeValue::Beats(beats) = authored {
            return Ok(Self::beats(beats));
        }
        let input = if duration {
            TimeInput::Duration(TimeDuration(authored))
        } else {
            TimeInput::Position(TimePosition(authored))
        };
        let beats = context.resolve(input, None)?.beats;
        Ok(Self { authored, beats })
    }
}

fn read_time_alias(
    node: &Element,
    context: &TimeContext,
    current_name: &str,
    alias_name: &str,
    duration: bool,
    default: f64,
) -> Result<Coordinate> {
    let current = node
        .one(current_name)
        .map(|field| {
            if field.attr("type").is_some() {
                Coordinate::read(field, duration, context)
            } else {
                let beats = field.number()?;
                if duration && beats < 0.0 {
                    return Err(field.issue(
                        "value",
                        Some("#text"),
                        Some(field.text()?),
                        "The duration must be nonnegative.",
                        "Supply a nonnegative duration.",
                    ));
                }
                Ok(Coordinate::beats(beats))
            }
        })
        .transpose()?;
    if let Some(alias) = node.one(alias_name) {
        let legacy = Coordinate::read(alias, duration, context)?;
        if current.is_some_and(|v| v.authored != legacy.authored) {
            return Err(alias.issue(
                "conflict",
                None,
                None,
                "SoundObject time aliases disagree.",
                "Keep one canonical time representation or equal aliases.",
            ));
        }
        return Ok(legacy);
    }
    Ok(current.unwrap_or(Coordinate::beats(default)))
}
