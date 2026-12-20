//! Clip an authored line to the same frame as the ruler and score bars.
use super::{AutomationParameter, Axis};
use crate::style::scale;
use gpui_kit::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CurveSpace {
    first: f64,
    interval: f64,
    spacing: Pixels,
    pub(super) rem: Pixels,
    pub(super) height: Pixels,
    left: Pixels,
    right: Pixels,
}

pub(super) struct Geometry {
    /// Row-local stroke. The paint origin may move independently of the curve.
    pub(super) stroke: Vec<Point<Pixels>>,
    pub(super) handles: Vec<Handle>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Handle {
    pub(super) index: usize,
    pub(super) center: Point<Pixels>,
}

impl CurveSpace {
    pub(super) fn new(
        axis: Axis,
        row: Bounds<Pixels>,
        visible: Bounds<Pixels>,
        rem: Pixels,
    ) -> Self {
        Self {
            first: axis.first,
            interval: axis.interval,
            spacing: rem * axis.spacing,
            rem,
            height: row.size.height,
            left: visible.left() - row.left(),
            right: visible.right() - row.left(),
        }
    }

    pub(super) fn x(self, beat: f64) -> Pixels {
        self.spacing * (beat / self.interval - self.first) as f32
    }

    pub(super) fn beat(self, x: Pixels) -> f64 {
        ((self.first + f64::from(f32::from(x)) / f64::from(f32::from(self.spacing)))
            * self.interval)
            .clamp(-f64::MAX, f64::MAX)
    }

    fn y(self, line: &AutomationParameter, value: f64) -> Pixels {
        let inset = px(5. * scale(self.rem));
        if line.min == line.max || self.height <= inset * 2. {
            return self.height / 2.;
        }
        let fraction = if (line.max - line.min).is_finite() {
            (value - line.min) / (line.max - line.min)
        } else {
            (value / 2. - line.min / 2.) / (line.max / 2. - line.min / 2.)
        };
        inset + (self.height - inset * 2.) * (1. - fraction.clamp(0., 1.) as f32)
    }

    pub(super) fn value(self, line: &AutomationParameter, y: Pixels) -> f64 {
        let inset = px(5. * scale(self.rem));
        if self.height <= inset * 2. {
            return line.min;
        }
        let fraction = (1.
            - f64::from(f32::from(y - inset)) / f64::from(f32::from(self.height - inset * 2.)))
        .clamp(0., 1.);
        line.min * (1. - fraction) + line.max * fraction
    }

    pub(super) fn point(
        self,
        line: &AutomationParameter,
        (beat, value): (f64, f64),
    ) -> Point<Pixels> {
        point(self.x(beat), self.y(line, value))
    }

    #[cfg(test)]
    pub(super) fn geometry(self, line: &AutomationParameter, show_handles: bool) -> Geometry {
        self.preview_geometry(line, &line.points, show_handles)
    }

    pub(super) fn preview_geometry(
        self,
        line: &AutomationParameter,
        points: &[(f64, f64)],
        show_handles: bool,
    ) -> Geometry {
        let mut stroke = Vec::new();
        let mut handles = Vec::new();
        let Some(&(last, tail)) = points.last() else {
            return Geometry { stroke, handles };
        };
        // The culling predicate uses the same mapping as drawing. Converting the
        // clip back to beats can round past one side of an equal-beat jump.
        if show_handles {
            let radius = px(4. * scale(self.rem));
            let start = points.partition_point(|p| self.x(p.0) < self.left - radius);
            let end = points.partition_point(|p| self.x(p.0) <= self.right + radius);
            handles.extend((start..end).map(|index| {
                let (beat, value) = points[index];
                Handle {
                    index,
                    center: point(self.x(beat), self.y(line, value)),
                }
            }));
        }
        // The mask still clips paint to the actual row. Keep the stroke
        // radius and the preceding sampling column on either side so a jump
        // at the edge has the same visible stroke as in an uncropped view.
        let padding = px(scale(self.rem) + 1.);
        let clip_left = self.left - padding;
        let clip_right = self.right + padding;
        let mut push = |x, value| {
            let pos = point(x, self.y(line, value));
            if f32::from(pos.y).is_finite() && stroke.last() != Some(&pos) {
                stroke.push(pos);
            }
        };
        if points.len() == 1 {
            let left = clip_left.max(self.x(0.));
            if left <= clip_right {
                push(left, tail);
                push(clip_right, tail);
            }
            return Geometry { stroke, handles };
        }

        let curve = line.evaluation_curve();
        let start = points
            .partition_point(|p| self.x(p.0) < clip_left)
            .saturating_sub(1);
        let end = (points.partition_point(|p| self.x(p.0) <= clip_right) + 1).min(points.len());
        for pair in points[start..end].windows(2) {
            let from = pair[0];
            let to = pair[1];
            let start_x = self.x(from.0);
            let end_x = self.x(to.0);
            let left = start_x.max(clip_left);
            let right = end_x.min(clip_right);
            if right < left {
                continue;
            }
            if left == start_x {
                push(left, from.1);
            }
            if from.0 == to.0 {
                push(right, to.1);
                continue;
            }
            // Keep exact authored beats at segment endpoints.
            let value_at = |x: Pixels| {
                let beat = if x == start_x {
                    from.0
                } else if x == end_x {
                    to.0
                } else {
                    self.beat(x).clamp(from.0, to.0)
                };
                curve.between(from, to, beat)
            };
            let mut previous = value_at(left);
            push(left, previous);
            if curve.is_step() {
                push(right, previous);
            } else if curve.requires_sampling() {
                // Sample at logical pixel columns anchored to the full axis.
                // The quantizer may have arbitrarily many steps per column.
                let mut x = left;
                while x < right {
                    let next = px(f32::from(x).floor() + 1.).min(right);
                    let value = value_at(next);
                    if !curve.is_quantized() || value != previous || next == right {
                        if curve.is_quantized() && previous != value {
                            let mut before = x;
                            let mut after = next;
                            // Resolve the visible jump inside this pixel. Multiple
                            // jumps in the same column share its vertical stroke.
                            for _ in 0..8 {
                                let middle = (before + after) / 2.;
                                if value_at(middle) == previous {
                                    before = middle;
                                } else {
                                    after = middle;
                                }
                            }
                            push(after, previous);
                            push(after, value);
                        }
                        push(next, value);
                    }
                    x = next;
                    previous = value;
                }
            } else {
                push(right, value_at(right));
            }
            if right == end_x {
                push(right, to.1);
            }
        }
        let tail_start = self.x(last).max(clip_left);
        if tail_start <= clip_right {
            push(tail_start, tail);
            push(clip_right, tail);
        }
        Geometry { stroke, handles }
    }
}
