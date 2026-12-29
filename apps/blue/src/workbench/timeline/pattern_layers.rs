//! Pattern Layer Groups use the shared beat axis. A continuous stroke on
//! one row is a single inclusive interval, even after reversing direction.
use super::*;
use blue_data::project::{
    LayerEdit, MAX_PATTERN_CELL_INDEX, MAX_PATTERN_CELL_WRITES, PatternCellUpdate,
};
use structure::StructureScope;

#[derive(Clone, Copy)]
struct Span {
    first: u32,
    last: u32,
    active: bool,
}

impl Span {
    fn include(&mut self, index: u32) -> bool {
        self.first = self.first.min(index);
        self.last = self.last.max(index);
        (self.last - self.first) < MAX_PATTERN_CELL_WRITES as u32
    }
}

pub(super) struct Stroke {
    pub(super) scope: StructureScope,
    pub(super) space: DragSpace,
    viewport: Bounds<Pixels>,
    offset: Point<Pixels>,
    row: LayerKey,
    start: Point<Pixels>,
    group: String,
    length: u32,
    span: Span,
    _guard: DragGuard,
    _escape: Subscription,
}

pub(super) fn hit(space: DragSpace, x: Pixels, length: u32) -> Option<u32> {
    let local = x / space.rem;
    let axis = space.axis;
    if !(0.0..axis.width()).contains(&local) {
        return None;
    }
    let mut index = (axis.beat(local) / f64::from(length)).floor();
    // Resolve round-off at the same physical edge used by the painter.
    let boundary = axis.x((index + 1.) * f64::from(length));
    if x == space.rem * boundary && boundary > axis.x(index * f64::from(length)) {
        index += 1.;
    }
    (0.0..=f64::from(MAX_PATTERN_CELL_INDEX))
        .contains(&index)
        .then_some(index as u32)
}

// Seek to the first visible cell. At subpixel scale skip all active
// indices already covered by a single pixel, including dense long scores.
fn visible_cells(steps: &[u32], first: u32, end: u32, pixels: f64, mut draw: impl FnMut(u32)) {
    let mut rest = &steps[steps.partition_point(|&i| i < first)..];
    while let Some((&i, tail)) = rest.split_first() {
        if i >= end {
            break;
        }
        draw(i);
        rest = if pixels >= 1. {
            tail
        } else {
            let bucket = (f64::from(i) * pixels).floor();
            &tail[tail.partition_point(|&j| (f64::from(j) * pixels).floor() == bucket)..]
        };
    }
}

fn grid_lines(first: u32, end: u32, pixels: f64) -> impl Iterator<Item = u32> {
    let stride = (1. / pixels).ceil().max(1.) as u32;
    let start = first.div_ceil(stride).saturating_mul(stride);
    (start..end).step_by(stride as usize)
}

impl Timeline {
    pub(super) fn pattern_draft_blocked(&self, cx: &App) -> bool {
        self.inline_draft_blocked(cx)
            || self
                .owner
                .upgrade()
                .is_none_or(|owner| owner.read(cx).competing_project_draft(cx))
    }

    pub(super) fn pattern_grid(
        &self,
        blank: Stateful<Div>,
        LayerPosition(g, l): LayerPosition,
        layer: &TimelineLayer,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let group = &self.groups[g];
        let Some(length) = group.pattern_beats_length else {
            return blank;
        };
        let axis = paint.axis;
        let rem = paint.rem;
        let weak = cx.weak_entity();
        let key = layer.key.clone();
        let preview = self
            .stroke
            .as_ref()
            .filter(|s| s.row == key)
            .map(|s| s.span);
        let focused = self.focused_cell(&key, cx);
        let grid = blank.child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| {
                    let clip = bounds.intersect(&window.content_mask().bounds);
                    if clip.size.width <= px(0.) || clip.size.height <= px(0.) {
                        return;
                    }
                    let Some(entity) = weak.upgrade() else {
                        return;
                    };
                    let Some(row) = entity
                        .read(cx)
                        .groups
                        .get(g)
                        .and_then(|group| group.layers.get(l))
                        .filter(|row| row.key == key)
                    else {
                        return;
                    };
                    let beats = f64::from(length);
                    let first =
                        (axis.beat((clip.left() - bounds.left()) / rem) / beats).floor() as u32;
                    let end =
                        (axis.beat((clip.right() - bounds.left()) / rem) / beats).ceil() as u32;
                    let pixels =
                        f64::from(rem / px(1.)) * beats * f64::from(axis.spacing) / axis.interval;
                    // The group step, rather than the ruler tick interval, separates
                    // even empty cells. Thin subpixel grids to integral steps.
                    for index in grid_lines(first, end, pixels) {
                        let x = rem * axis.x(f64::from(index) * beats);
                        window.paint_quad(fill(
                            Bounds {
                                origin: bounds.origin + point(x, px(0.)),
                                size: size(px(1.), bounds.size.height),
                            },
                            rgb(palette::GRID_LINE),
                        ));
                    }
                    let mut block = |start: u32, stop: u32, color| {
                        let x = rem * axis.x(f64::from(start) * beats);
                        let right = rem * axis.x(f64::from(stop) * beats);
                        let rect = Bounds {
                            origin: bounds.origin + point(x, px(0.)),
                            size: size((right - x).max(px(1.)), bounds.size.height),
                        };
                        window.paint_quad(fill(rect, rgba(color)));
                    };
                    let mut draw = |a: u32, b: u32| {
                        if a < b {
                            visible_cells(&row.active_steps, a, b, pixels, |i| {
                                block(i, i + 1, palette::SCORE_PATTERN_CELL)
                            });
                        }
                    };
                    if let Some(p) = preview {
                        draw(first, end.min(p.first));
                        draw(first.max(p.last + 1), end);
                        if p.active && p.first < end && p.last >= first {
                            block(p.first, p.last + 1, palette::SCORE_PATTERN_PREVIEW);
                        }
                    } else {
                        draw(first, end);
                    }
                    if let Some(index) = focused
                        && entity.read(cx).stroke_focus.is_focused(window)
                    {
                        let x = bounds.left() + rem * axis.x(f64::from(index) * beats);
                        let right = bounds.left() + rem * axis.x(f64::from(index + 1) * beats);
                        let mark = Bounds::new(
                            point(x, bounds.bottom() - px(2.)),
                            size((right - x).max(px(1.)), px(2.)),
                        );
                        window.paint_quad(fill(mark, rgb(palette::FOCUS)));
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
        let Some(scope) = self.structure_scope(true, paint, cx) else {
            return grid;
        };
        let row = layer.key.clone();
        let group = group.key.to_opaque_id();
        grid.cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                w.prevent_default();
                s.cancel_placement(cx);
                if s.settle_timeline_draft_on_press(w, cx)
                    || !s.structure_current(&scope, w, cx)
                    || s.pattern_draft_blocked(cx)
                    || w.has_active_dialog(cx)
                    || w.rem_size() != rem
                {
                    return;
                }
                let viewport = s.scroll.bounds();
                let offset = s.scroll.offset();
                let space = DragSpace { axis, rem };
                let Some(index) = hit(space, e.position.x - viewport.left() - offset.x, length)
                else {
                    return;
                };
                let Some(layer) = s
                    .groups
                    .get(g)
                    .and_then(|group| group.layers.get(l))
                    .filter(|layer| layer.key == row)
                else {
                    return;
                };
                let active = layer.active_steps.binary_search(&index).is_err();
                let weak = cx.weak_entity();
                let host = w.window_handle();
                let escape = cx.intercept_keystrokes(move |e, w, cx| {
                    if e.keystroke.key == "escape" && w.window_handle() == host {
                        let _ = weak.update(cx, |s, cx| {
                            if s.stroke.is_some() {
                                s.cancel_stroke(cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                });
                s.cells.forget_target();
                w.focus(&s.stroke_focus, cx);
                s.stroke = Some(Stroke {
                    scope: scope.clone(),
                    space,
                    viewport,
                    offset,
                    row: row.clone(),
                    start: e.position,
                    group: group.clone(),
                    length,
                    span: Span {
                        first: index,
                        last: index,
                        active,
                    },
                    _guard: DragGuard::new(&s.stroke_focus, w, cx, Self::cancel_stroke),
                    _escape: escape,
                });
                cx.notify();
            }),
        )
    }

    pub(super) fn cancel_stroke(&mut self, cx: &mut Context<Self>) {
        if self.stroke.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn invalidate_stroke(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.stroke.as_ref().is_some_and(|s| {
            !self.structure_current(&s.scope, w, cx)
                || self.pattern_draft_blocked(cx)
                || w.has_active_dialog(cx)
                || !self.stroke_focus.is_focused(w)
                || !s.space.matches(w.rem_size(), self.header_width(w))
                || self.scroll.bounds() != s.viewport
                || self.scroll.offset() != s.offset
        }) {
            self.cancel_stroke(cx);
        }
    }

    pub(super) fn update_stroke(
        &mut self,
        position: Point<Pixels>,
        release: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_stroke(w, cx);
        let Some(mut s) = self.stroke.take() else {
            return;
        };
        cx.notify();
        if !s.viewport.contains(&position) {
            return;
        }
        let Some(index) = hit(
            s.space,
            position.x - s.viewport.left() - s.offset.x,
            s.length,
        ) else {
            return;
        };
        if !s.span.include(index) {
            return;
        }
        if !release {
            self.stroke = Some(s);
            return;
        }
        if let Some(history) = self.project.read(cx).history() {
            let layer = s.row.to_opaque_id();
            let updates = (s.span.first..=s.span.last)
                .map(|index| PatternCellUpdate {
                    layer: layer.clone(),
                    index,
                    active: s.span.active,
                })
                .collect();
            let patch = history
                .document()
                .layer_patch(s.group, LayerEdit::SetPatternCells { updates });
            if s.span.first == s.span.last && (position.y - s.start.y).abs() <= px(2.) {
                cx.emit(CellEdit::paint(patch, s.scope, s.row, index));
            } else {
                // A range or a stroke released over a different row is
                // not an unambiguous keyboard destination.
                cx.emit(ProjectOperation::Layer(patch));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, DragSpace, MAX_ZOOM, hit, px, visible_cells};

    #[test]
    fn sparse_and_dense_work_is_viewport_bounded() {
        assert_eq!(
            super::grid_lines(5, 10, 33.).collect::<Vec<_>>(),
            [5, 6, 7, 8, 9]
        );
        assert_eq!(super::grid_lines(5, 10, 0.25).collect::<Vec<_>>(), [8]);
        let dense: Vec<_> = (0..1_000_000).collect();
        let mut seen = Vec::new();
        visible_cells(&dense, 618_011, 618_014, 12., |i| seen.push(i));
        assert_eq!(seen, [618_011, 618_012, 618_013]);
        seen.clear();
        visible_cells(&dense, 0, 1_000_000, 1. / 4096., |i| seen.push(i));
        assert_eq!(seen.len(), 245);
    }

    #[test]
    fn physical_boundary_belongs_to_next_cell_at_each_zoom() {
        for zoom in 0..=MAX_ZOOM {
            let axis = Axis::new(std::iter::empty(), zoom, None);
            for rem in [px(13.), px(15.6), px(19.5)] {
                let space = DragSpace { axis, rem };
                let edge = rem * axis.x(4.);
                assert_eq!(hit(space, edge - px(0.01), 4), Some(0));
                assert_eq!(hit(space, edge, 4), Some(1));
                assert_eq!(hit(space, px(-1.), 4), None);
                assert_eq!(hit(space, px(f32::NAN), 4), None);
            }
        }
    }
}
