use blue_data::project::{PatternCell, PatternGridProjection};
use gpui_kit::*;
use std::{collections::BTreeSet, ops::Range};

pub(super) const CELL: f32 = 20.;

pub(super) fn inactive_row(row: usize) -> u32 {
    if row.is_multiple_of(2) {
        crate::style::palette::PATTERN_ROW_EVEN
    } else {
        crate::style::palette::PATTERN_ROW_ODD
    }
}

pub(super) fn step_enabled(grid: &PatternGridProjection, cell: PatternCell) -> bool {
    grid.rows[cell.row].steps.as_bytes().get(cell.step) == Some(&b'1')
}

/// Scroll in cells. Keeping the offsets in f64 preserves individual steps
/// even when the width of the entire authored grid exceeds pixel precision.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Scroll {
    pub(super) columns: f64,
    pub(super) rows: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GridSpace {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) clip: Bounds<Pixels>,
    pub(super) rem: Pixels,
    pub(super) scroll: Scroll,
    pub(super) cell_size: Pixels,
    steps: usize,
    rows: usize,
}

impl GridSpace {
    pub(super) fn new(
        bounds: Bounds<Pixels>,
        rem: Pixels,
        scroll: Scroll,
        grid: &PatternGridProjection,
    ) -> Self {
        let cell_size = rem * crate::style::rem_value(CELL);
        let steps = grid.beats.saturating_mul(grid.subdivisions);
        let rows = grid.rows.len();
        let max_columns = steps as f64 - f64::from(bounds.size.width / cell_size);
        let max_rows = rows as f64 - f64::from(bounds.size.height / cell_size);
        Self {
            bounds,
            clip: bounds,
            rem,
            scroll: Scroll {
                columns: scroll.columns.clamp(0., max_columns.max(0.)),
                rows: scroll.rows.clamp(0., max_rows.max(0.)),
            },
            cell_size,
            steps,
            rows,
        }
    }

    pub(super) fn column(self, step: usize) -> Pixels {
        self.cell_size * (step as f64 - self.scroll.columns) as f32
    }

    pub(super) fn row(self, row: usize) -> Pixels {
        self.cell_size * (row as f64 - self.scroll.rows) as f32
    }

    pub(super) fn columns(self) -> Range<usize> {
        let span = f64::from(self.bounds.size.width / self.cell_size);
        self.scroll.columns.floor() as usize
            ..((self.scroll.columns + span).ceil() as usize).min(self.steps)
    }

    pub(super) fn rows(self) -> Range<usize> {
        let span = f64::from(self.bounds.size.height / self.cell_size);
        self.scroll.rows.floor() as usize
            ..((self.scroll.rows + span).ceil() as usize).min(self.rows)
    }

    pub(super) fn cell_at(self, cursor: Point<Pixels>) -> Option<PatternCell> {
        if !self.clip.contains(&cursor) {
            return None;
        }
        let local = cursor - self.bounds.origin;
        let step = (self.scroll.columns + f64::from(local.x / self.cell_size)).floor() as usize;
        let row = (self.scroll.rows + f64::from(local.y / self.cell_size)).floor() as usize;
        (row < self.rows && step < self.steps).then_some(PatternCell { row, step })
    }

    pub(super) fn paint(
        self,
        grid: &PatternGridProjection,
        preview: Option<(bool, &BTreeSet<PatternCell>)>,
        window: &mut Window,
    ) {
        let origin = self.bounds.origin;
        let width = self.column(self.steps).min(self.bounds.size.width);
        let height = self.row(self.rows.max(1)).min(self.bounds.size.height);
        if width <= px(0.) || height <= px(0.) {
            return;
        }
        let cells_per_beat = grid.subdivisions.max(1);
        let cell_scale = crate::style::scale(self.rem);
        let grid_bounds = Bounds::new(origin, size(width, height));
        let columns = self.columns();
        let rows = self.rows();

        window.with_content_mask(Some(ContentMask { bounds: self.clip }), |window| {
            window.paint_quad(fill(grid_bounds, rgb(0)));
            for row in rows.clone() {
                let y = origin.y + self.row(row);
                for step in columns.clone() {
                    let cell = PatternCell { row, step };
                    let enabled = match preview {
                        Some((enabled, cells)) if cells.contains(&cell) => enabled,
                        _ => step_enabled(grid, cell),
                    };
                    let inset = px(3. * cell_scale);
                    let side = px(15. * cell_scale);
                    let bounds = Bounds::new(
                        point(origin.x + self.column(step) + inset, y + inset),
                        size(side, side),
                    );
                    let color = if enabled {
                        crate::style::palette::PATTERN_ENABLED
                    } else {
                        inactive_row(row)
                    };
                    window.paint_quad(fill(bounds, rgb(color)).corner_radii(px(5. * cell_scale)));
                }
                line(
                    window,
                    point(origin.x, y),
                    size(width, px(1.)),
                    crate::style::palette::PATTERN_GRID,
                );
            }

            for step in columns.start..=columns.end {
                let x = self.column(step);
                if x >= px(0.) && x <= width {
                    let (thickness, color) = if step.is_multiple_of(cells_per_beat) {
                        (1., crate::style::palette::PATTERN_EDGE)
                    } else {
                        (0.5, crate::style::palette::PATTERN_GRID)
                    };
                    line(
                        window,
                        point(origin.x + x, origin.y),
                        size(px(thickness), height),
                        color,
                    );
                }
            }
        });
    }
}

fn line(window: &mut Window, origin: Point<Pixels>, size: Size<Pixels>, color: u32) {
    window.paint_quad(fill(Bounds::new(origin, size), rgb(color)));
}

/// Connect sample points so fast drags paint every crossed step. The caller
/// only supplies points inside a single fixed viewport.
pub(super) fn stroke_cells(
    start: PatternCell,
    end: PatternCell,
) -> impl Iterator<Item = PatternCell> {
    // A half-cell tie must hit the same row when retracing a diagonal.
    let (start, end) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let mut step = start.step as i64;
    let mut row = start.row as i64;
    let last_step = end.step as i64;
    let last_row = end.row as i64;
    let dx = (last_step - step).abs();
    let dy = -(last_row - row).abs();
    let step_direction = (last_step - step).signum();
    let row_direction = (last_row - row).signum();
    let mut error = dx + dy;
    let mut done = false;

    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let cell = PatternCell {
            row: row as usize,
            step: step as usize,
        };
        done = step == last_step && row == last_row;
        if !done {
            let twice_error = 2 * error;
            if twice_error >= dy {
                error += dy;
                step += step_direction;
            }
            if twice_error <= dx {
                error += dx;
                row += row_direction;
            }
        }
        Some(cell)
    })
}

#[cfg(test)]
mod tests {
    use super::{GridSpace, Scroll, stroke_cells};
    use blue_data::project::{PatternCell, PatternGridProjection, PatternRowProjection};
    use gpui_kit::{Bounds, point, px, size};

    fn grid(beats: usize, subdivisions: usize, rows: usize) -> PatternGridProjection {
        PatternGridProjection {
            id: "pattern".into(),
            beats,
            subdivisions,
            rows: (0..rows)
                .map(|_| PatternRowProjection {
                    name: "Pulse".into(),
                    score: String::new(),
                    muted: false,
                    solo: false,
                    steps: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn scrolling_and_hit_testing_share_fractional_zoom_geometry() {
        let viewport = Bounds::new(point(px(50.), px(77.)), size(px(75.), px(60.)));
        let space = GridSpace::new(
            viewport,
            px(20.),
            Scroll {
                columns: 2.5,
                rows: 1.2,
            },
            &grid(4, 4, 6),
        );
        assert_eq!(space.columns(), 2..6);
        assert_eq!(space.rows(), 1..4);

        let center = viewport.origin
            + point(
                space.column(4) + space.cell_size * 0.5,
                space.row(2) + space.cell_size * 0.5,
            );
        assert_eq!(space.cell_at(center), Some(PatternCell { row: 2, step: 4 }));
        assert_eq!(space.cell_at(point(px(49.), center.y)), None);
    }

    #[test]
    fn huge_dimensions_keep_the_last_steps_precise_and_paint_range_bounded() {
        let viewport = Bounds::new(point(px(50.), px(77.)), size(px(100.), px(20.)));
        let grid = grid(65_535, 65_535, 0);
        let count = grid.beats * grid.subdivisions;
        let space = GridSpace::new(
            viewport,
            px(16.),
            Scroll {
                columns: count as f64,
                rows: 1.,
            },
            &grid,
        );
        assert_eq!(space.columns(), count - 5..count);
        assert_eq!(space.column(count - 2), px(60.));
        assert_eq!(space.column(count - 1), px(80.));
        assert!(space.rows().is_empty());
        assert_eq!(space.cell_at(point(px(131.), px(80.))), None);
    }

    #[test]
    fn strokes_cover_each_crossed_step_in_both_directions() {
        let start = PatternCell { row: 3, step: 2 };
        let end = PatternCell { row: 5, step: 6 };
        let expected = vec![
            start,
            PatternCell { row: 4, step: 3 },
            PatternCell { row: 4, step: 4 },
            PatternCell { row: 5, step: 5 },
            end,
        ];
        assert_eq!(stroke_cells(start, end).collect::<Vec<_>>(), expected);
        assert_eq!(stroke_cells(end, start).collect::<Vec<_>>(), expected);
        assert_eq!(stroke_cells(start, start).collect::<Vec<_>>(), vec![start]);
    }
}
