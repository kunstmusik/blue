//! The line and tempo mappings of Electron's note processors. Keep the
//! authored text separate from its render interpretation.
#[derive(Retained, Debug, Clone)]
pub(in crate::project::score) struct Mapping {
    text: String,
    pairs: Vec<(f64, f64)>,
}

impl Mapping {
    pub(in crate::project::score) fn parse(text: &str, tempo: bool) -> Option<Self> {
        let whitespace = crate::project::format::is_ecmascript_whitespace;
        let number = |text: &str| text.parse::<f64>().ok().filter(|value| value.is_finite());
        let mut tokens = text.split(whitespace).filter(|token| !token.is_empty());
        let mut pairs = Vec::new();
        let mut previous = 0.;
        while let Some(beat) = tokens.next() {
            let beat = number(beat)?;
            let value = number(tokens.next()?)?;
            if beat < previous || (tempo && value <= 0.) {
                return None;
            }
            pairs.push((beat, value));
            previous = beat;
        }
        (!pairs.is_empty()).then(|| Self {
            text: text.into(),
            pairs,
        })
    }

    pub(in crate::project::score) fn text(&self) -> &str {
        &self.text
    }

    pub(in crate::project::score) fn value_at(&self, beat: f64) -> Option<f64> {
        let index = self
            .pairs
            .partition_point(|&(x, _)| x <= beat)
            .checked_sub(1)?;
        let (left, value) = self.pairs[index];
        let Some(&(right, next)) = self.pairs.get(index + 1) else {
            return Some(value);
        };
        Some((next - value) * ((beat - left) / (right - left)) + value)
    }

    pub(in crate::project::score) fn tempo(&self) -> TempoMap<'_> {
        let mut seconds = 0.;
        let mut segments = Vec::with_capacity(self.pairs.len());
        for (&(left, tempo), &(right, next)) in self.pairs.iter().zip(&self.pairs[1..]) {
            let rate = 60. / ((tempo + next) / 2.);
            segments.push((seconds, rate));
            seconds += (right - left) * rate;
        }
        let (_, last) = self.pairs[self.pairs.len() - 1];
        segments.push((seconds, 60. / last));
        TempoMap {
            points: &self.pairs,
            segments,
        }
    }
}

pub(in crate::project::score) struct TempoMap<'a> {
    points: &'a [(f64, f64)],
    segments: Vec<(f64, f64)>,
}

impl TempoMap<'_> {
    pub(in crate::project::score) fn seconds(&self, beat: f64) -> f64 {
        let segment = self.points[1..].partition_point(|&(next, _)| next < beat);
        let (seconds, rate) = self.segments[segment];
        seconds + (beat - self.points[segment].0) * rate
    }
}
