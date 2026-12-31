//! Designer geometry in unzoomed canvas coordinates.
use super::super::layout::{Placed, Rect};
use blue_data::project::{BsbEdit, BsbGrid, BsbKind, BsbOrientation, BsbPosition, BsbWidget};

#[cfg(test)]
mod tests;

const HANDLE_SIZE: f32 = 5.;
const MAX_COORD: i64 = i32::MAX as i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    Right,
    Left,
    Bottom,
    Top,
}

impl Handle {
    fn is_horizontal(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }
}

/// The same inside-edge rectangles are used for painting and hit testing.
pub(super) fn handles(item: &Placed) -> Vec<(Handle, Rect)> {
    use Handle::*;
    let Rect { x, y, w, h } = item.outer;
    let mid_x = x + (w - HANDLE_SIZE) * 0.5;
    let mid_y = y + (h - HANDLE_SIZE) * 0.5;
    [
        (Right, x + w - HANDLE_SIZE, mid_y),
        (Left, x, mid_y),
        (Bottom, mid_x, y + h - HANDLE_SIZE),
        (Top, mid_x, y),
    ]
    .into_iter()
    .filter(|(handle, _, _)| size(&item.widget.kind, *handle).is_some())
    .map(|(handle, x, y)| {
        (
            handle,
            Rect {
                x,
                y,
                w: HANDLE_SIZE,
                h: HANDLE_SIZE,
            },
        )
    })
    .collect()
}

fn size(kind: &BsbKind, handle: Handle) -> Option<(i64, i64)> {
    use BsbKind::*;
    let horizontal = handle.is_horizontal();
    // The extent includes such things as readouts, titles and selector rails.
    // Resize always starts at the authored size and never bakes those into it.
    Some(match kind {
        Group { width, height, .. } | LineObject { width, height, .. } => {
            if horizontal {
                (*width, 60)
            } else {
                (*height, 40)
            }
        }
        XyController { width, height, .. } => (if horizontal { *width } else { *height }, 60),
        Knob { width, .. } => (*width, 30),
        TextField { width, .. } if horizontal => (*width, 50),
        FileSelector { width, .. } if horizontal => (*width, 10),
        Slider {
            orientation,
            length,
            ..
        }
        | SliderBank {
            orientation,
            length,
            ..
        } if (*orientation == BsbOrientation::Horizontal) == horizontal => (*length, 50),
        _ => return None,
    })
}

/// New objects use the grid cell containing the pointer.
pub(super) fn snap((x, y): (f32, f32), grid: BsbGrid) -> (i64, i64) {
    fn coordinate(value: f32, size: i64, snap: bool) -> i64 {
        let size = size.max(1) as f64;
        let value = f64::from(value);
        let rounded = if snap {
            (value / size).floor() * size
        } else {
            (value + 0.5).floor()
        };
        (rounded as i64).clamp(0, MAX_COORD)
    }
    (
        coordinate(x, grid.width, grid.snap),
        coordinate(y, grid.height, grid.snap),
    )
}

// Dragging quantizes the displacement, preserving preexisting off-grid positions.
// Half steps round toward positive infinity, matching Electron on both sides.
fn drag_delta(delta: f32, size: i64, snap: bool) -> i64 {
    let step = if snap { size.max(1) as f64 } else { 1. };
    (((f64::from(delta) / step) + 0.5).floor() * step) as i64
}

pub(super) fn movement(
    siblings: &[BsbWidget],
    selection: &[String],
    delta: (f32, f32),
    grid: BsbGrid,
) -> Vec<BsbPosition> {
    let (dx, dy) = (
        drag_delta(delta.0, grid.width, grid.snap),
        drag_delta(delta.1, grid.height, grid.snap),
    );
    if (dx, dy) == (0, 0) || !delta.0.is_finite() || !delta.1.is_finite() {
        return Vec::new();
    }
    let selected: Vec<_> = siblings
        .iter()
        .filter(|widget| selection.contains(&widget.id))
        .collect();
    let translate = |coordinate: fn(&BsbWidget) -> i64, delta: i64| {
        let mut coordinates = selected.iter().map(|widget| i128::from(coordinate(widget)));
        let first = coordinates.next()?;
        let (min, max) = coordinates.fold((first, first), |(min, max), value| {
            (min.min(value), max.max(value))
        });
        let (lower, upper) = (-min, i128::from(MAX_COORD) - max);
        (lower <= upper).then(|| i128::from(delta).clamp(lower, upper))
    };
    let (Some(dx), Some(dy)) = (translate(|w| w.x, dx), translate(|w| w.y, dy)) else {
        return Vec::new();
    };
    if (dx, dy) == (0, 0) {
        return Vec::new();
    }
    selected
        .into_iter()
        .map(|widget| BsbPosition {
            widget: widget.id.clone(),
            x: (i128::from(widget.x) + dx) as i64,
            y: (i128::from(widget.y) + dy) as i64,
        })
        .collect()
}

pub(super) fn resize(
    item: &Placed,
    handle: Handle,
    delta: (f32, f32),
    grid: BsbGrid,
) -> Option<BsbEdit> {
    let (start, minimum) = size(&item.widget.kind, handle)?;
    // A legacy or child-sized group can have a stored extent smaller
    // than the editor minimum. A shrink must not grow it or move its origin.
    let minimum = minimum.min(start);
    let horizontal = handle.is_horizontal();
    let (delta, step, origin) = if horizontal {
        (delta.0, grid.width, item.widget.x)
    } else {
        (delta.1, grid.height, item.widget.y)
    };
    let movement = drag_delta(delta, step, grid.snap);
    if !delta.is_finite() || movement == 0 {
        return None;
    }
    let leading = matches!(handle, Handle::Left | Handle::Top);
    let mut next_origin = origin;
    let amount = if leading {
        let origin = i128::from(origin);
        let start = i128::from(start);
        let movement = i128::from(movement).min(start - i128::from(minimum));
        next_origin = (origin + movement).clamp(0, i128::from(MAX_COORD)) as i64;
        start + origin - i128::from(next_origin)
    } else {
        i128::from(start) + i128::from(movement)
    };
    let amount = amount.clamp(i128::from(minimum), i128::from(MAX_COORD)) as i64;
    if (amount, next_origin) == (start, origin) {
        return None;
    }
    let widget = item.widget.id.clone();
    let width = horizontal.then_some(amount);
    let height = (!horizontal).then_some(amount);
    if leading {
        let (x, y) = if horizontal {
            (next_origin, item.widget.y)
        } else {
            (item.widget.x, next_origin)
        };
        Some(BsbEdit::ResizeFrom {
            widget,
            width,
            height,
            x,
            y,
        })
    } else {
        Some(BsbEdit::Resize {
            widget,
            width,
            height,
        })
    }
}

/// Apply the pending operation to detached siblings before measuring them again.
pub(super) fn apply_preview(siblings: &mut [BsbWidget], edit: &BsbEdit) {
    match edit {
        BsbEdit::MoveWidgets { positions } => {
            for widget in siblings {
                if let Some(position) = positions.iter().find(|p| p.widget == widget.id) {
                    (widget.x, widget.y) = (position.x, position.y);
                }
            }
        }
        BsbEdit::Resize {
            widget,
            width,
            height,
        }
        | BsbEdit::ResizeFrom {
            widget,
            width,
            height,
            ..
        } => {
            let Some(widget) = siblings.iter_mut().find(|w| w.id == *widget) else {
                return;
            };
            if let BsbEdit::ResizeFrom { x, y, .. } = edit {
                (widget.x, widget.y) = (*x, *y);
            }
            use BsbKind::*;
            match &mut widget.kind {
                Group {
                    width: w,
                    height: h,
                    ..
                }
                | XyController {
                    width: w,
                    height: h,
                    ..
                }
                | LineObject {
                    width: w,
                    height: h,
                    ..
                } => {
                    *w = width.unwrap_or(*w);
                    *h = height.unwrap_or(*h);
                }
                Knob { width: size, .. }
                | TextField { width: size, .. }
                | FileSelector { width: size, .. }
                | Slider { length: size, .. }
                | SliderBank { length: size, .. } => {
                    *size = width.or(*height).unwrap_or(*size);
                }
                _ => {}
            }
        }
        _ => {}
    }
}
