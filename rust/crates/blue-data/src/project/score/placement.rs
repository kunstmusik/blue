//! Authored SoundObject placement, legacy aliases and cached beat resolution.
pub(super) mod edit;
pub(in crate::project) use edit::PlacementAction;
pub use edit::{PlacementEdit, PlacementPatch};

use super::super::coordinate;
use super::{Chain, Element, Result, Writer};
use crate::time::{TimeContext, TimeDuration, TimeInput, TimePosition, TimeValue};
#[derive(Retained, Clone, Debug)]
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
        kind: &str,
        context: &TimeContext,
    ) -> Result<Self> {
        let behavior = node
            .one("timeBehavior")
            .map(|field| TimeBehavior::read(field, kind, node))
            .transpose()?
            .unwrap_or(default_behavior);
        let repeat = if let Some(repeat) = node.one("repeatPoint") {
            if matches!(kind, "Comment" | "AudioFile")
                && !matches!(repeat.text()?.trim(), "-1" | "-1.0")
            {
                return Err(repeat.unsupported("a repeat point on a fixed-time object"));
            }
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
            start: read_time_alias(node, context, START_FIELDS, false, 0.0)?,
            duration: read_time_alias(node, context, DURATION_FIELDS, true, 4.0)?,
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

    // Only PolyObject has these historical attributes. Compare before the
    // Score root forces NONE, and compare authored units, not resolved beats.
    pub(super) fn apply_poly_attributes(&mut self, node: &Element) -> Result<()> {
        let check = |child: Option<&Element>, field: &str, equal: bool| {
            if let Some(child) = child
                && !equal
            {
                return Err(child.issue(
                    "conflict",
                    Some(field),
                    None,
                    "PolyObject attribute and child aliases disagree.",
                    "Make both forms agree.",
                ));
            }
            Ok(())
        };
        if let Some(name) = node.attr("name") {
            check(node.one("name"), "name", self.name == name)?;
            self.name = name.to_owned();
        }
        for (attribute, fields, target) in [
            ("startTime", START_FIELDS, &mut self.start),
            ("duration", DURATION_FIELDS, &mut self.duration),
        ] {
            if let Some(raw) = node.attr(attribute) {
                let beats = node.attr_number(attribute)?;
                if attribute == "duration" && beats < 0.0 {
                    return Err(node.issue(
                        "value",
                        Some("@duration"),
                        Some(raw),
                        "The duration must be nonnegative.",
                        "Supply a nonnegative duration.",
                    ));
                }
                // A competing development-era coordinate is authored data too.
                let child = fields.iter().find_map(|name| node.one(name));
                check(child, attribute, target.authored == TimeValue::Beats(beats))?;
                *target = Coordinate::beats(beats);
            }
        }
        if let Some(raw) = node.attr("timeBehavior") {
            let behavior = TimeBehavior::named(raw).ok_or_else(|| {
                node.issue(
                    "value",
                    Some("@timeBehavior"),
                    Some(raw),
                    "Unsupported time behavior.",
                    "Use a supported behavior.",
                )
            })?;
            check(
                node.one("timeBehavior"),
                "timeBehavior",
                self.behavior == behavior,
            )?;
            self.behavior = behavior;
        }
        if node.attr("backgroundColor").is_some() {
            let color = node.attr_int("backgroundColor", i32::MIN.into(), i32::MAX.into())? as i32;
            check(
                node.one("backgroundColor"),
                "backgroundColor",
                self.background_color == color,
            )?;
            self.background_color = color;
        }
        Ok(())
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

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TimeBehavior {
    /// Retained XML only. Public edits may select a normal mode but cannot
    /// introduce this sentinel. Private inverses restore it on undo.
    #[serde(skip_deserializing)]
    NotSupported = -1,
    Scale = 0,
    RepeatClassic = 1,
    None = 2,
    Repeat = 3,
}

impl TimeBehavior {
    fn named(raw: &str) -> Option<Self> {
        match raw {
            "SCALE" => Some(Self::Scale),
            "REPEAT_CLASSIC" => Some(Self::RepeatClassic),
            "NONE" => Some(Self::None),
            "REPEAT" => Some(Self::Repeat),
            _ => None,
        }
    }

    fn read(node: &Element, kind: &str, owner: &Element) -> Result<Self> {
        // Named and Zak lines use placement coordinates directly. Embedded CSD is
        // inert. Other scalable objects need separate transform semantics.
        let unsupported = || match kind {
            "Comment" | "AudioFile" | "FrozenSoundObject" => Ok(Self::None),
            "LineObject" | "ZakLineObject" | "CSDSoundObject" => Ok(Self::NotSupported),
            // Legacy Sound always migrates to Audio. An explicit Machine
            // can suppress its authored score timing only in Audio mode.
            "Sound" => Ok(Self::NotSupported),
            "Machine" if owner.required("outputMode")?.text()? == "AUDIO" => Ok(Self::NotSupported),
            _ => Err(node.unsupported("the NOT_SUPPORTED time behavior")),
        };
        let raw = node.text()?;
        if matches!(kind, "Comment" | "AudioFile") && !matches!(raw.trim(), "-1" | "NOT_SUPPORTED")
        {
            return Err(node.unsupported("an editable mode on a fixed-time object"));
        }
        if raw == "NOT_SUPPORTED" {
            return unsupported();
        }
        if let Some(behavior) = Self::named(raw) {
            return Ok(behavior);
        }
        let behavior = match node.integer(-1, 3)? {
            -1 => return unsupported(),
            0 => Self::Scale,
            1 => Self::RepeatClassic,
            2 => Self::None,
            3 => Self::Repeat,
            _ => unreachable!(),
        };
        Ok(behavior)
    }
}

// The immutable timing map belongs to this loaded score. Keep the original
// coordinate for XML and cache its resolved beat value for all render passes.
#[derive(Retained, Clone, Copy, Debug, PartialEq)]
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

pub(super) const START_FIELDS: &[&str] = &["startTime", "startTimePosition", "startTimeUnit"];
pub(super) const DURATION_FIELDS: &[&str] = &[
    "subjectiveDuration",
    "subjectiveDurationTD",
    "subjectiveDurationUnit",
    "durationUnit",
];

// SL-H05 direct TimeUnit writers used position-like names for intervals too.
// Normalize only the discriminator, preserving source paths and authored units.
fn read_unit(field: &Element, duration: bool, context: &TimeContext) -> Result<Coordinate> {
    let kind = field.attr("type").unwrap_or_default();
    let canonical = match kind {
        "BeatTime" => "BEATS",
        "TimeValue" => "TIME",
        "FrameValue" => "FRAME",
        _ => {
            return Err(field.issue(
                "type",
                Some("@type"),
                Some(kind),
                "Unsupported development-era TimeUnit representation.",
                "Convert this time form in a compatible historical editor; no default value was substituted.",
            ));
        }
    };
    let mut unit = field.clone();
    for (key, value) in &mut unit.attributes {
        if key == "type" {
            *value = canonical.into();
        }
    }
    Coordinate::read(&unit, duration, context)
}

fn read_time_alias(
    node: &Element,
    context: &TimeContext,
    fields: &[&str],
    duration: bool,
    default: f64,
) -> Result<Coordinate> {
    let mut current = node
        .one(fields[0])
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
    for name in &fields[1..] {
        let Some(alias) = node.one(name) else {
            continue;
        };
        let legacy = if name.ends_with("Unit") {
            read_unit(alias, duration, context)?
        } else {
            Coordinate::read(alias, duration, context)?
        };
        if current.is_some_and(|v| v.authored != legacy.authored) {
            return Err(alias.issue(
                "conflict",
                None,
                None,
                "SoundObject time aliases disagree.",
                "Keep one canonical time representation or equal aliases.",
            ));
        }
        current = Some(legacy);
    }
    Ok(current.unwrap_or(Coordinate::beats(default)))
}
