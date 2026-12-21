//! Authored geometry shared by named and Zak score lines. XML readers retain
//! historical values; stricter editor rules apply only to authored changes.
use crate::project::{EditError, bsb::Line, mixer::Resolution, operation::named};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreLinePoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreLine {
    pub min: f64,
    pub max: f64,
    pub resolution: String,
    pub color: i32,
    pub right_bound: bool,
    pub end_points_linked: bool,
    #[serde(deserialize_with = "named_list")]
    pub points: Vec<ScoreLinePoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedScoreLine {
    pub name: String,
    #[serde(deserialize_with = "named")]
    pub line: ScoreLine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZakScoreLine {
    pub channel: i64,
    #[serde(deserialize_with = "named")]
    pub line: ScoreLine,
}

pub(super) fn named_list<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
    struct Named<T>(#[serde(deserialize_with = "named")] T);

    Ok(Vec::<Named<T>>::deserialize(d)?
        .into_iter()
        .map(|item| item.0)
        .collect())
}

impl From<&Line> for ScoreLine {
    fn from(line: &Line) -> Self {
        Self {
            min: line.min,
            max: line.max,
            resolution: line.resolution.text.clone(),
            color: line.color,
            right_bound: line.right_bound,
            end_points_linked: line.linked,
            points: line
                .points
                .iter()
                .map(|&(x, y)| ScoreLinePoint { x, y })
                .collect(),
        }
    }
}

impl ScoreLine {
    /// Create a neutral, two-point curve with the score editor's line color.
    pub fn authored(index: usize) -> Self {
        use crate::project::automation::COLORS;
        let index = index % COLORS.len();
        // Electron's shared line editor uses a different shade at this slot
        // than the automation palette.
        let color = if index == 6 {
            0x68228b
        } else {
            COLORS[index] as i32
        };
        Self {
            min: 0.,
            max: 1.,
            resolution: "-1".into(),
            color,
            right_bound: true,
            end_points_linked: false,
            points: vec![
                ScoreLinePoint { x: 0., y: 0.5 },
                ScoreLinePoint { x: 1., y: 0.5 },
            ],
        }
    }

    fn prepare(&self, previous: Option<&Self>, name: String) -> Result<Line, EditError> {
        let resolution =
            Resolution::decimal(&self.resolution).ok_or(EditError::InvalidScoreLineResolution)?;
        if previous.is_none_or(|old| old.resolution != resolution.text)
            && resolution.value < 0.
            && resolution.value != -1.
        {
            return Err(EditError::InvalidScoreLineResolution);
        }

        if previous.is_none_or(|old| old.min != self.min || old.max != self.max)
            && (!self.min.is_finite()
                || !self.max.is_finite()
                || self.min >= self.max
                || !(self.max - self.min).is_finite())
        {
            return Err(EditError::InvalidScoreLineBounds);
        }
        if previous.is_none_or(|old| old.points != self.points) {
            self.check_points(previous)?;
        }
        self.check_endpoints(previous)?;
        Ok(Line {
            name,
            min: self.min,
            max: self.max,
            resolution,
            color: self.color,
            right_bound: self.right_bound,
            linked: self.end_points_linked,
            points: self.points.iter().map(|point| (point.x, point.y)).collect(),
        })
    }

    fn check_points(&self, previous: Option<&Self>) -> Result<(), EditError> {
        let inside =
            |p: &ScoreLinePoint| (0. ..=1.).contains(&p.x) && (self.min..=self.max).contains(&p.y);
        // A range edit can leave existing samples outside the new range,
        // as in Electron. Later gestures still validate moved or inserted samples.
        let key = |p: &ScoreLinePoint| (p.x.to_bits(), p.y.to_bits());
        let mut prior_outliers = HashMap::new();
        for point in previous
            .into_iter()
            .flat_map(|line| &line.points)
            .filter(|p| !inside(p))
        {
            *prior_outliers.entry(key(point)).or_insert(0usize) += 1;
        }
        if self.points.windows(2).any(|pair| pair[0].x > pair[1].x) {
            return Err(EditError::InvalidScoreLinePoints);
        }
        for point in self.points.iter().filter(|p| !inside(p)) {
            let count = prior_outliers
                .get_mut(&key(point))
                .filter(|count| **count > 0)
                .ok_or(EditError::InvalidScoreLinePoints)?;
            *count -= 1;
        }
        Ok(())
    }

    fn check_endpoints(&self, previous: Option<&Self>) -> Result<(), EditError> {
        let Some(first) = self.points.first() else {
            if self.right_bound
                && previous.is_none_or(|old| !old.right_bound || !old.points.is_empty())
            {
                return Err(EditError::InvalidScoreLineEndpoints);
            }
            return Ok(());
        };
        let last = self.points.last().unwrap_or(first);
        if previous.is_none_or(|old| old.points.first() != Some(first)) && first.x != 0. {
            return Err(EditError::InvalidScoreLineEndpoints);
        }
        if self.right_bound
            && previous.is_none_or(|old| {
                !old.right_bound
                    || old.points.last() != Some(last)
                    || (old.points.len() >= 2 && self.points.len() < 2)
            })
            && (self.points.len() < 2 || last.x != 1.)
        {
            return Err(EditError::InvalidScoreLineEndpoints);
        }
        if self.end_points_linked
            && self.points.len() >= 2
            && previous.is_none_or(|old| {
                !old.end_points_linked
                    || old.points.len() < 2
                    || old.points.first().is_none_or(|point| point.y != first.y)
                    || old.points.last().is_none_or(|point| point.y != last.y)
            })
            && first.y != last.y
        {
            return Err(EditError::InvalidScoreLineEndpoints);
        }
        Ok(())
    }
}

pub(super) fn prepare_named(
    lines: &[NamedScoreLine],
    previous: &[NamedScoreLine],
) -> Result<Vec<Line>, EditError> {
    prepare(
        lines,
        previous,
        |row| (row.name.as_str(), &row.line),
        |name, line, old| {
            if old.is_none_or(|previous| previous.name != name)
                && (name.is_empty()
                    || !name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
            {
                return Err(EditError::InvalidScoreLineIdentity);
            }
            line.prepare(old.map(|row| &row.line), name.to_owned())
        },
    )
}

pub(super) fn prepare_zak(
    lines: &[ZakScoreLine],
    previous: &[ZakScoreLine],
) -> Result<Vec<(i64, Line)>, EditError> {
    prepare(
        lines,
        previous,
        |row| (row.channel, &row.line),
        |channel, line, old| {
            if !(0..=i64::from(i32::MAX)).contains(&channel) {
                return Err(EditError::InvalidScoreLineIdentity);
            }
            Ok((
                channel,
                line.prepare(old.map(|row| &row.line), String::new())?,
            ))
        },
    )
}

fn prepare<'a, T: 'a, K: Eq + Hash + Copy, R>(
    lines: &'a [T],
    previous: &'a [T],
    fields: impl Fn(&'a T) -> (K, &'a ScoreLine),
    build: impl Fn(K, &ScoreLine, Option<&T>) -> Result<R, EditError>,
) -> Result<Vec<R>, EditError> {
    let keys: HashSet<_> = lines.iter().map(|row| fields(row).0).collect();
    if keys.len() != lines.len() {
        return Err(EditError::InvalidScoreLineIdentity);
    }
    let old_by_key: HashMap<_, _> = previous.iter().map(|row| (fields(row).0, row)).collect();
    lines
        .iter()
        .enumerate()
        .map(|(slot, row)| {
            let (key, line) = fields(row);
            // A rename/channel edit in place preserves independent legacy
            // fields. Reordered rows with the same key keep their own history.
            let old = old_by_key.get(&key).copied().or_else(|| {
                previous
                    .get(slot)
                    .filter(|row| !keys.contains(&fields(row).0))
            });
            build(key, line, old)
        })
        .collect()
}
