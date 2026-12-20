//! Reposition one span with one-sided anchors. Outside intervals must retain
//! their curve segments and playback quantization after an XML round trip.
use super::{AutomationParameter, EditError, Invalid, Point, finite};
use crate::project::mixer::{Curve, Resolution};
use std::{cmp::Ordering, ops::RangeInclusive};

pub(super) fn span(start: f64, end: f64) -> Result<RangeInclusive<f64>, EditError> {
    finite(start)?;
    finite(end)?;
    if start < 0. || end < start {
        return Err(Invalid);
    }
    Ok(start..=end)
}

pub(super) fn transform(
    parameter: &AutomationParameter,
    resolution: &Resolution,
    start: f64,
    end: f64,
    time: impl Fn(f64) -> f64,
) -> Result<Vec<Point>, EditError> {
    let source = span(start, end)?;
    let old = &parameter.points;
    let dst_start = finite(time(start))?.max(0.);
    let dst_end = finite(time(end))?.max(0.);
    let destination = span(dst_start, dst_end)?;
    if source == destination || !old.iter().skip(1).any(|p| source.contains(&p.0)) {
        return Ok(old.clone());
    }
    let first = old[0];
    let curve = Curve::from_name(&parameter.curve).ok_or(Invalid)?;

    let mut next = vec![first];
    for &(x, y) in &old[1..] {
        if source.contains(&x) {
            next.push((finite(time(x))?.max(0.), y));
        } else if !destination.contains(&x) {
            next.push((x, y));
        }
    }
    next.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));

    // Restore the inside edges of the moved material, then stitch the exposed
    // one-sided edges of the original timeline onto the result.
    let value = |x, left| side_value(old, x, left, curve);
    let mut edges = vec![
        ((dst_start, value(start, false)), false),
        ((dst_end, value(end, true)), true),
    ];

    let mut outside_edges = vec![(start.min(dst_start), true), (end.max(dst_end), false)];
    if end < dst_start || dst_end < start {
        // A disjoint move leaves the vacated interval at its left-side value.
        // The right anchor restores the prior curve across the gap.
        edges.push(((end, value(start, true)), true));
        outside_edges.extend([(end.min(dst_end), false), (start.max(dst_start), true)]);
    }
    for (x, left) in outside_edges {
        edges.push(((x, value(x, left)), left));
    }

    // An edge can initially lie on an interpolated segment which another
    // anchor later splits. Once explicit, that side is stable. At most one
    // knot per side can be added, including on disjoint moves.
    for _ in 0..edges.len() {
        let count = next.len();
        for &(point, left) in &edges {
            anchor(&mut next, point, left, curve);
        }
        if next.len() == count {
            break;
        }
    }
    if edges
        .iter()
        .any(|&((x, y), left)| side_value(&next, x, left, curve) != y)
    {
        return Err(Invalid);
    }

    if next.first() != Some(&first)
        || next.iter().any(|&(_, y)| {
            !y.is_finite() || resolution.normalize_line_value(y, parameter.min, parameter.max) != y
        })
        || !outside_preserved(old, &next, &source, &destination, curve, resolution)
    {
        return Err(Invalid);
    }
    Ok(next)
}

fn side_value(points: &[Point], time: f64, left: bool, curve: Curve) -> f64 {
    let lo = points.partition_point(|p| p.0 < time);
    let hi = points.partition_point(|p| p.0 <= time);
    if lo != hi {
        return points[if left { lo } else { hi - 1 }].1;
    }
    Segment::after(points, time).value(curve, time)
}

fn anchor(points: &mut Vec<Point>, point: Point, left: bool, curve: Curve) {
    if side_value(points, point.0, left, curve) == point.1 {
        return;
    }
    let mut at = points.partition_point(|p| p.0 < point.0 || (!left && p.0 == point.0));
    if at == 0 && point.0 == points[0].0 {
        // Beat zero evaluates the protected point, even with ties.
        at = 1;
    }
    points.insert(at, point);
}

#[derive(Clone, Copy, PartialEq)]
struct Segment {
    start: Point,
    end: Option<Point>,
}

impl Segment {
    fn after(points: &[Point], time: f64) -> Self {
        // Keep playback's extrapolation for a legacy nonzero first time.
        let i = points.partition_point(|p| p.0 <= time).max(1);
        let start = points[i - 1];
        let end = points.get(i).copied().filter(|p| p.0 != start.0);
        Self { start, end }
    }

    fn value(self, curve: Curve, time: f64) -> f64 {
        self.end
            .map_or(self.start.1, |end| curve.interpolate(time, self.start, end))
    }

    fn rate(self, curve: Curve) -> f64 {
        self.end.map_or(0., |(end, value)| {
            let (x, y) = self.start;
            match curve {
                Curve::Step => 0.,
                Curve::Linear => (value - y) / (end - x),
                Curve::Exponential => (value.max(0.0001) / y.max(0.0001)).ln() / (end - x),
            }
        })
    }

    fn bias(self, resolution: &Resolution) -> f64 {
        if self.end.is_some_and(|end| end.1 < self.start.1) && resolution.value > 0. {
            resolution.value * 0.99
        } else {
            0.
        }
    }

    fn evaluated(self, curve: Curve, time: f64, resolution: &Resolution) -> f64 {
        let value = self.value(curve, time);
        if self.end.is_some() {
            resolution.quantize(value + self.bias(resolution), true)
        } else {
            value
        }
    }

    fn equivalent(
        self,
        other: Self,
        curve: Curve,
        time: f64,
        right: f64,
        resolution: &Resolution,
    ) -> bool {
        if self == other {
            return true;
        }
        // Introducing a boundary knot changes the rounding of the slope.
        // For continuous affine pieces, bound the error over the entire
        // outside interval by checking both one-sided endpoints. Quantized
        // curves must still prove exact playback across every threshold.
        if curve == Curve::Linear && resolution.value <= 0. && right.is_finite() {
            let ends = [time, right].map(|x| (self.value(curve, x), other.value(curve, x)));
            let scale = ends
                .iter()
                .fold(0.0_f64, |m, (a, b)| m.max(a.abs()).max(b.abs()));
            return scale.is_finite()
                && ends
                    .iter()
                    .all(|(a, b)| (a - b).abs() <= 16. * f64::EPSILON * scale);
        }
        let rate = self.rate(curve);
        let other_rate = other.rate(curve);
        if rate == 0. && other_rate == 0. {
            return self.evaluated(curve, time, resolution)
                == other.evaluated(curve, time, resolution);
        }
        // Rebasing a ramp can round a floating-point result across a playback
        // quantization threshold even with identical mathematical slopes.
        // A linear segment with the same origin and rate performs the same
        // operations. Exponential evaluation also depends on the other end.
        if resolution.value > 0. && (curve != Curve::Linear || self.start != other.start) {
            return false;
        }
        rate.is_finite()
            && rate == other_rate
            && self.value(curve, time) == other.value(curve, time)
            && self.bias(resolution) == other.bias(resolution)
    }
}

fn outside_preserved(
    old: &[Point],
    next: &[Point],
    source: &RangeInclusive<f64>,
    destination: &RangeInclusive<f64>,
    curve: Curve,
    resolution: &Resolution,
) -> bool {
    let mut cuts: Vec<_> = old
        .iter()
        .chain(next)
        .map(|p| p.0)
        .filter(|&x| x >= 0.)
        .collect();
    cuts.extend([
        0.,
        *source.start(),
        *source.end(),
        *destination.start(),
        *destination.end(),
    ]);
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    cuts.dedup();
    let covered = |left, right| {
        [source, destination]
            .iter()
            .any(|s| left >= *s.start() && right <= *s.end())
    };
    let unchanged = |left: f64, right: f64| {
        covered(left, right)
            || Segment::after(old, left).equivalent(
                Segment::after(next, left),
                curve,
                left,
                right,
                resolution,
            )
    };
    cuts.windows(2).all(|w| unchanged(w[0], w[1])) && unchanged(cuts[cuts.len() - 1], f64::INFINITY)
}
