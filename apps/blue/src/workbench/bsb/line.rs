//! Line canvas geometry and detached performance edits.
use super::layout::{Placed, Rect};
use blue_data::project::{BsbEdit, BsbKind, BsbLine};
use gpui_kit::Modifiers;

const PLOT_INSET: f32 = 5.;
const HIT_RADIUS: f32 = 8.;

pub(super) enum Action {
    Select(usize),
    Drag(LineDrag),
    Delete(BsbEdit),
}

pub(super) struct LineDrag {
    plot: Rect,
    line: usize,
    point: usize,
    origin: (f32, f32),
    initial: Vec<(f64, f64)>,
    inserted: bool,
}

pub(super) fn plot(body: Rect, width: f32, height: f32) -> Option<(Rect, f32)> {
    if width <= 2. * PLOT_INSET || height <= 2. * PLOT_INSET || body.w <= 0. || body.h <= 0. {
        return None;
    }
    let ratio = (body.w / width).min(body.h / height);
    Some((
        Rect {
            x: body.x + (body.w - width * ratio) * 0.5 + PLOT_INSET * ratio,
            y: body.y + (body.h - height * ratio) * 0.5 + PLOT_INSET * ratio,
            w: (width - 2. * PLOT_INSET) * ratio,
            h: (height - 2. * PLOT_INSET) * ratio,
        },
        ratio,
    ))
}

pub(super) fn selector(row: Rect) -> [Rect; 2] {
    let half = row.w * 0.5;
    let width = half.min(28.);
    let inset = (half - width).min(4.);
    let height = row.h.min(20.);
    let left = Rect {
        x: row.x + inset,
        y: row.y + (row.h - height) * 0.5,
        w: width,
        h: height,
    };
    [
        left,
        Rect {
            x: row.x + row.w - (inset + width),
            ..left
        },
    ]
}

pub(super) fn point_position(rect: Rect, line: &BsbLine, (x, y): (f64, f64)) -> (f32, f32) {
    let span = line.max - line.min;
    let y_fraction = if span == 0. {
        0.
    } else if span.is_finite() {
        (y - line.min) / span
    } else {
        (y * 0.5 - line.min * 0.5) / (line.max * 0.5 - line.min * 0.5)
    };
    (
        rect.x + x as f32 * rect.w,
        rect.y + (1. - y_fraction.clamp(0., 1.) as f32) * rect.h,
    )
}

pub(super) fn press(
    item: &Placed,
    selected: usize,
    pos: (f32, f32),
    right: bool,
    modifiers: Modifiers,
) -> Option<Action> {
    let BsbKind::LineObject {
        width,
        height,
        locked,
        lines,
        ..
    } = &item.widget.kind
    else {
        return None;
    };
    let index = if selected < lines.len() { selected } else { 0 };
    let line = lines.get(index)?;
    if let Some(row) = item.value.filter(|row| row.contains(pos)) {
        if right {
            return None;
        }
        let [previous, next] = selector(row);
        if previous.contains(pos) {
            let previous = if index == 0 {
                lines.len() - 1
            } else {
                index - 1
            };
            return Some(Action::Select(previous));
        }
        return next
            .contains(pos)
            .then_some(Action::Select((index + 1) % lines.len()));
    }
    if *locked || line.lock.is_some() || !item.body.contains(pos) {
        return None;
    }
    let (rect, _) = plot(item.body, *width as f32, *height as f32)?;
    let cursor = (
        pos.0.clamp(rect.x, rect.x + rect.w),
        pos.1.clamp(rect.y, rect.y + rect.h),
    );
    let hit = line.points.iter().position(|&point| {
        let (x, y) = point_position(rect, line, point);
        (x - cursor.0).hypot(y - cursor.1) <= HIT_RADIUS
    });
    if right {
        let point = hit.filter(|&point| point > 0 && point + 1 < line.points.len())?;
        let mut points = line.points.clone();
        points.remove(point);
        return valid_points(line, &points)
            .then(|| Action::Delete(edit(item.widget.id.clone(), index, points)));
    }

    let mut initial = line.points.clone();
    let point = if let Some(point) = hit {
        point
    } else {
        let (x, mut y) = coordinates(rect, line, pos);
        if modifiers.alt {
            y = value_at(line, x);
        }
        insert(line, &mut initial, (x, y.clamp(line.min, line.max)))
    };
    Some(Action::Drag(LineDrag {
        plot: rect,
        line: index,
        point,
        origin: pos,
        initial,
        inserted: hit.is_none(),
    }))
}

impl LineDrag {
    /// Apply to the disposable item only. Its owner fences the drag and
    /// submits the last returned edit on release.
    pub(super) fn update(
        &self,
        item: &mut Placed,
        pos: (f32, f32),
        _modifiers: Modifiers,
    ) -> Option<BsbEdit> {
        let BsbKind::LineObject {
            locked: false,
            lines,
            ..
        } = &mut item.widget.kind
        else {
            return None;
        };
        let line = lines.get_mut(self.line)?;
        if line.lock.is_some() || !pos.0.is_finite() || !pos.1.is_finite() {
            return None;
        }
        if pos == self.origin && !self.inserted {
            line.points.clone_from(&self.initial);
            return None;
        }

        let mut points = self.initial.clone();
        if pos != self.origin {
            let (x, y) = coordinates(self.plot, line, pos);
            let first = self.point == 0;
            let last = self.point + 1 == points.len();
            let x = if first {
                0.
            } else if last && line.right_bound {
                1.
            } else {
                let min = points[self.point - 1].0.max(0.);
                let max = points.get(self.point + 1).map_or(1., |p| p.0.min(1.));
                if min > max {
                    return None;
                }
                x.clamp(min, max)
            };
            points[self.point] = (x, y);
            link_endpoints(line, &mut points, self.point);
        }
        if !valid_points(line, &points) {
            return None;
        }
        line.points.clone_from(&points);
        (self.inserted || points != self.initial)
            .then(|| edit(item.widget.id.clone(), self.line, points))
    }
}

fn interpolate(start: f64, end: f64, t: f64) -> f64 {
    let span = end - start;
    if t == 1. {
        end
    } else if span.is_finite() {
        start + span * t
    } else {
        start * (1. - t) + end * t
    }
}

fn coordinates(rect: Rect, line: &BsbLine, pos: (f32, f32)) -> (f64, f64) {
    let x = f64::from((pos.0 - rect.x) / rect.w).clamp(0., 1.);
    let from_top = f64::from((pos.1 - rect.y) / rect.h).clamp(0., 1.);
    let y = interpolate(line.min, line.max, 1. - from_top);
    // Line resolution is retained as metadata. Both Electron and Java let
    // performers place BSB control points continuously.
    (x, y.clamp(line.min, line.max))
}

fn value_at(line: &BsbLine, x: f64) -> f64 {
    let index = line.points.partition_point(|point| point.0 < x);
    match (
        index
            .checked_sub(1)
            .and_then(|index| line.points.get(index)),
        line.points.get(index),
    ) {
        (Some(&(x0, y0)), Some(&(x1, y1))) => interpolate(y0, y1, (x - x0) / (x1 - x0)),
        (Some(&(_, y)), None) | (None, Some(&(_, y))) => y,
        (None, None) => line.min.midpoint(line.max),
    }
}

fn insert(line: &BsbLine, points: &mut Vec<(f64, f64)>, point: (f64, f64)) -> usize {
    if points.is_empty() {
        // Empty line payloads can begin a curve with the required anchors.
        if point.0 > 0. {
            points.push((0., point.1));
        }
        if line.right_bound && point.0 < 1. {
            points.push((1., point.1));
        }
    }
    let mut index = points.partition_point(|p| p.0 < point.0);
    if index == 0 && point.0 == 0. && points.first().is_some_and(|p| p.0 == 0.) {
        index = 1;
    }
    points.insert(index, point);
    link_endpoints(line, points, index);
    index
}

fn link_endpoints(line: &BsbLine, points: &mut [(f64, f64)], edited: usize) {
    let last = points.len() - 1;
    if line.end_points_linked {
        if edited == 0 {
            points[last].1 = points[0].1;
        } else if edited == last {
            points[0].1 = points[last].1;
        }
    }
}

fn valid_points(line: &BsbLine, points: &[(f64, f64)]) -> bool {
    let Some((first, last)) = points.first().zip(points.last()) else {
        return false;
    };
    first.0 == 0.
        && (!line.right_bound || last.0 == 1.)
        && (!line.end_points_linked || first.1 == last.1)
        && points
            .iter()
            .all(|&(x, y)| (0. ..=1.).contains(&x) && (line.min..=line.max).contains(&y))
        && points.windows(2).all(|p| p[0].0 <= p[1].0)
}

fn edit(widget: String, index: usize, points: Vec<(f64, f64)>) -> BsbEdit {
    BsbEdit::SetLine {
        widget,
        index,
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{BsbBindingLock, BsbLineSeparator, BsbResolution, BsbWidget};

    fn item() -> Placed {
        let outer = Rect {
            x: 12.,
            y: 249.,
            w: 324.,
            h: 126.,
        };
        let body = Rect {
            x: outer.x + 1.,
            y: outer.y + 1.,
            w: 322.,
            h: 96.,
        };
        let value = Some(Rect {
            y: body.y + body.h,
            h: 28.,
            ..body
        });
        let curve = BsbLine {
            name: "curve".into(),
            min: 0.,
            max: 1.,
            color: 0,
            right_bound: true,
            end_points_linked: false,
            resolution: BsbResolution {
                text: "0.01".into(),
                value: 0.01,
            },
            points: vec![(0., 0.), (0.25, 1.), (1., 0.)],
            lock: None,
        };
        Placed {
            widget: BsbWidget {
                id: "envelope".into(),
                name: "envelope".into(),
                x: 12,
                y: 249,
                comment: String::new(),
                kind: BsbKind::LineObject {
                    width: 324,
                    height: 98,
                    x_max: 1.,
                    relative_x_values: true,
                    leading_zero: true,
                    locked: false,
                    separator: BsbLineSeparator::Space,
                    lines: vec![curve.clone(), curve],
                },
            },
            outer,
            body,
            label: None,
            value,
            sliders: Vec::new(),
            text: Vec::new(),
        }
    }

    fn position(item: &Placed, x: f32, from_top: f32) -> (f32, f32) {
        let (rect, _) = plot(item.body, 324., 98.).unwrap();
        (rect.x + rect.w * x, rect.y + rect.h * from_top)
    }

    fn curve(item: &mut Placed, index: usize) -> &mut BsbLine {
        let BsbKind::LineObject { lines, .. } = &mut item.widget.kind else {
            panic!("expected line object");
        };
        &mut lines[index]
    }

    fn drag(item: &Placed, index: usize, pos: (f32, f32), modifiers: Modifiers) -> LineDrag {
        let Some(Action::Drag(drag)) = press(item, index, pos, false, modifiers) else {
            panic!("expected line drag");
        };
        drag
    }

    #[test]
    fn tap_preserves_existing_points_and_inserts_with_optional_interpolation() {
        let mut item = item();
        let original = curve(&mut item, 0).points.clone();
        let mut preview = item.clone();
        let modifiers = Modifiers::default();
        let peak = position(&item, 0.25, 0.);
        let near_peak = (peak.0 + 2., peak.1 + 1.);
        let gesture = drag(&item, 0, near_peak, modifiers);
        assert!(gesture.update(&mut preview, near_peak, modifiers).is_none());
        assert_eq!(curve(&mut preview, 0).points, original);

        let click = position(&item, 0.125, 0.17);
        let alt = Modifiers {
            alt: true,
            ..modifiers
        };
        let gesture = drag(&item, 0, click, alt);
        assert!(matches!(
            gesture.update(&mut preview, click, modifiers),
            Some(BsbEdit::SetLine { index: 0, points, .. })
                if points.len() == 4
                    && (points[1].0 - 0.125).abs() < 1e-6
                    && (points[1].1 - 0.5).abs() < 1e-6
        ));
        let gesture = drag(&item, 0, click, modifiers);
        gesture.update(&mut preview, click, modifiers).unwrap();
        assert!((curve(&mut preview, 0).points[1].1 - 0.83).abs() < 1e-6);
        assert_eq!(curve(&mut item, 0).points, original);
    }

    #[test]
    fn drag_clamps_to_neighbors_and_preserves_continuous_y_and_linked_endpoints() {
        let mut item = item();
        let line = curve(&mut item, 1);
        line.end_points_linked = true;
        line.points.insert(2, (0.5, 0.5));
        let mut preview = item.clone();
        let modifiers = Modifiers::default();

        let peak = position(&item, 0.25, 0.);
        let gesture = drag(&item, 1, peak, modifiers);
        let to = position(&item, 0.8, 0.233);
        gesture.update(&mut preview, to, modifiers).unwrap();
        assert_eq!(curve(&mut preview, 1).points[1].0, 0.5);
        assert!((curve(&mut preview, 1).points[1].1 - 0.767).abs() < 1e-6);
        assert!(gesture.update(&mut preview, peak, modifiers).is_none());
        assert_eq!(curve(&mut preview, 1).points, curve(&mut item, 1).points);

        for (from, to, y) in [(0., 0.7, 0.75), (1., 0.2, 0.5)] {
            let gesture = drag(&item, 1, position(&item, from, 1.), modifiers);
            let to = position(&item, to, 1. - y);
            gesture.update(&mut preview, to, modifiers).unwrap();
            let points = &curve(&mut preview, 1).points;
            assert_eq!(points.first().unwrap().0, 0.);
            assert_eq!(points.last().unwrap().0, 1.);
            assert!((points[0].1 - f64::from(y)).abs() < 1e-6);
            assert_eq!(points[0].1, points.last().unwrap().1);
        }
    }

    #[test]
    fn removal_protects_ends_and_selector_wraps_even_when_locked() {
        let mut item = item();
        let modifiers = Modifiers::default();
        assert!(matches!(
            press(&item, 1, position(&item, 0.25, 0.), true, modifiers),
            Some(Action::Delete(BsbEdit::SetLine { index: 1, points, .. }))
                if points == vec![(0., 0.), (1., 0.)]
        ));
        for x in [0., 1.] {
            assert!(press(&item, 0, position(&item, x, 1.), true, modifiers).is_none());
        }

        curve(&mut item, 1).lock = Some(BsbBindingLock::Ambiguous);
        assert!(press(&item, 1, position(&item, 0.25, 0.), false, modifiers).is_none());
        let BsbKind::LineObject { locked, .. } = &mut item.widget.kind else {
            panic!("expected line object");
        };
        *locked = true;
        let middle = position(&item, 0.25, 0.);
        assert!(press(&item, 0, middle, false, modifiers).is_none());
        assert!(press(&item, 0, middle, true, modifiers).is_none());

        let [left, right] = selector(item.value.unwrap());
        let center = |rect: Rect| (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        assert!(matches!(
            press(&item, 0, center(left), false, modifiers),
            Some(Action::Select(1))
        ));
        assert!(matches!(
            press(&item, 1, center(right), false, modifiers),
            Some(Action::Select(0))
        ));
    }

    #[test]
    fn selector_buttons_stay_within_their_halves_and_row_height() {
        for (w, h) in [(0., 27.), (1., 27.), (36., 28.), (63., 8.), (322., 28.)] {
            let row = Rect {
                x: 13.,
                y: 346.,
                w,
                h,
            };
            let [previous, next] = selector(row);
            let middle = row.x + row.w * 0.5;
            assert!(previous.x >= row.x && previous.x + previous.w <= middle);
            assert!(next.x >= middle && next.x + next.w <= row.x + row.w);
            for button in [previous, next] {
                assert_eq!(button.w, (w * 0.5).min(28.));
                assert_eq!(button.h, h.min(20.));
                assert!(button.y >= row.y && button.y + button.h <= row.y + row.h);
            }
        }
    }

    #[test]
    fn narrow_line_selector_previous_and_next_choose_different_lines() {
        let mut item = item();
        let BsbKind::LineObject { lines, .. } = &mut item.widget.kind else {
            panic!("expected line object");
        };
        lines.push(lines[0].clone());

        let row = item.value.as_mut().unwrap();
        // An authored canvasWidth of 38 leaves 36 px inside the border.
        row.w = 36.;
        let [previous, next] = selector(*row);
        let center = |rect: Rect| (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        let modifiers = Modifiers::default();

        assert!(matches!(
            press(&item, 1, center(previous), false, modifiers),
            Some(Action::Select(0))
        ));
        assert!(matches!(
            press(&item, 1, center(next), false, modifiers),
            Some(Action::Select(2))
        ));
    }

    #[test]
    fn empty_line_can_start_with_pinned_endpoints() {
        let mut item = item();
        let line = curve(&mut item, 0);
        line.points.clear();
        line.end_points_linked = true;
        let modifiers = Modifiers::default();
        let pos = position(&item, 0.5, 0.5);
        let gesture = drag(&item, 0, pos, modifiers);
        assert!(matches!(
            gesture.update(&mut item, pos, modifiers),
            Some(BsbEdit::SetLine { points, .. })
                if points.len() == 3
                    && points.first().unwrap().0 == 0.
                    && points.last().unwrap().0 == 1.
                    && points.first().unwrap().1 == points.last().unwrap().1
        ));
    }
}
