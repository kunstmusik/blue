//! The bottom editor for direct PatternObject placements.
//! Project history owns the data. The view holds only selection, scrolling and a paint preview.
mod grid;

use crate::{
    project::{PatternBinding, ProjectEditor},
    style::{palette, unit},
};
use blue_data::project::{PatternCell, PatternGridEdit, PatternGridPatch};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};
use grid::{CELL, GridSpace, Scroll, inactive_row, step_enabled, stroke_cells};
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

pub(crate) struct PatternEditor {
    project: Entity<ProjectEditor>,
    binding: Option<Rc<PatternBinding>>,
    editable: bool,
    row: usize,
    scroll: Scroll,
    viewport: Rc<Cell<Option<GridSpace>>>,
    focus: FocusHandle,
    gesture: Option<Paint>,
}

impl EventEmitter<PatternGridPatch> for PatternEditor {}

struct Paint {
    binding: Rc<PatternBinding>,
    space: GridSpace,
    enabled: bool,
    last: Option<PatternCell>,
    cells: BTreeSet<PatternCell>,
    _subscriptions: [Subscription; 3],
}

impl Paint {
    fn visit(&mut self, cursor: Point<Pixels>) {
        let next = self.space.cell_at(cursor);
        let previous = std::mem::replace(&mut self.last, next);
        if let Some(cell) = next {
            self.cells.extend(
                stroke_cells(previous.unwrap_or(cell), cell)
                    .filter(|cell| step_enabled(&self.binding.grid, *cell) != self.enabled),
            );
        }
    }
}

fn same_target(a: &PatternBinding, b: &PatternBinding) -> bool {
    a.document == b.document && a.grid.id == b.grid.id
}

fn same_binding(a: &PatternBinding, b: &PatternBinding) -> bool {
    same_target(a, b) && a.revision == b.revision
}

impl PatternEditor {
    pub(crate) fn new(project: Entity<ProjectEditor>, cx: &mut Context<Self>) -> Self {
        cx.observe(&project, |s, _, cx| s.sync_project(cx)).detach();
        let binding = project.read(cx).inspected_pattern();
        let editable = binding.is_some() && project.read(cx).can_set_range(cx);
        Self {
            project,
            binding,
            editable,
            row: 0,
            scroll: Scroll::default(),
            viewport: Default::default(),
            focus: cx.focus_handle(),
            gesture: None,
        }
    }

    fn sync_project(&mut self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let next = project.inspected_pattern();
        let editable = next.is_some() && project.can_set_range(cx);
        let previous = self.binding.as_deref();
        let next_ref = next.as_deref();
        let changed = match (previous, next_ref) {
            (None, None) => false,
            (Some(a), Some(b)) => !same_binding(a, b),
            _ => true,
        };
        if !changed && self.editable == editable {
            return;
        }
        if changed
            && !previous
                .zip(next_ref)
                .is_some_and(|(a, b)| same_target(a, b))
        {
            self.row = 0;
            self.scroll = Scroll::default();
        }
        if let Some(next) = next_ref {
            self.row = self.row.min(next.grid.rows.len().saturating_sub(1));
        }
        self.binding = next;
        self.editable = editable;
        self.cancel(cx);
        cx.notify();
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let active = self.gesture.take().is_some();
        if active {
            cx.notify();
        }
        active
    }

    fn valid_binding(&self, binding: &PatternBinding, cx: &App) -> bool {
        let project = self.project.read(cx);
        project.can_set_range(cx)
            && project
                .inspected_pattern()
                .is_some_and(|current| same_binding(binding, &current))
    }

    fn space(&self, binding: &PatternBinding, rem: Pixels) -> GridSpace {
        let previous = self.viewport.get();
        let mut space = GridSpace::new(
            previous.map(|s| s.bounds).unwrap_or_default(),
            rem,
            self.scroll,
            &binding.grid,
        );
        if let Some(last) = previous {
            space.clip = last.clip;
        }
        space
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(binding) = self.binding.as_deref() else {
            return;
        };
        let current = self.space(binding, window.rem_size());
        let delta = event.delta.pixel_delta(current.cell_size);
        let horizontal = event.modifiers.shift && delta.x == px(0.);
        let (dx, dy) = if horizontal {
            (delta.y, px(0.))
        } else {
            (delta.x, delta.y)
        };
        let next = GridSpace::new(
            current.bounds,
            current.rem,
            Scroll {
                columns: current.scroll.columns - f64::from(dx / current.cell_size),
                rows: current.scroll.rows - f64::from(dy / current.cell_size),
            },
            &binding.grid,
        )
        .scroll;
        if next != current.scroll {
            self.cancel(cx);
            self.scroll = next;
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn begin_paint(
        &mut self,
        binding: Rc<PatternBinding>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        // A wheel event, zoom or project edit can precede the next frame.
        // Never reinterpret the press using a different step or document.
        let space = self.space(&binding, window.rem_size());
        if self.viewport.get() != Some(space) || !self.valid_binding(&binding, cx) {
            return;
        }
        let Some(cell) = space.cell_at(event.position) else {
            return;
        };
        window.focus(&self.focus, cx);
        let view = cx.weak_entity();
        let own_window = window.window_handle();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == own_window
                && view.update(cx, |s, cx| s.cancel(cx)).unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&self.focus, window, |s, _, cx| {
            s.cancel(cx);
        });
        let activation = cx.observe_window_activation(window, |s, _, cx| {
            s.cancel(cx);
        });

        self.gesture = Some(Paint {
            enabled: !step_enabled(&binding.grid, cell),
            binding,
            space,
            last: Some(cell),
            cells: BTreeSet::from([cell]),
            _subscriptions: [escape, blur, activation],
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn valid_paint(&self, paint: &Paint, window: &Window, cx: &App) -> bool {
        self.valid_binding(&paint.binding, cx)
            && self.focus.is_focused(window)
            && paint.space == self.space(&paint.binding, window.rem_size())
    }

    fn move_paint(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(paint) = &self.gesture else { return };
        if !event.dragging() || !self.valid_paint(paint, window, cx) {
            self.cancel(cx);
            return;
        }
        if let Some(paint) = &mut self.gesture {
            let previous = paint.cells.len();
            paint.visit(event.position);
            if paint.cells.len() != previous {
                cx.notify();
            }
        }
    }

    fn release_paint(&mut self, event: &MouseUpEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(mut paint) = self.gesture.take() else {
            return;
        };
        cx.notify();
        cx.stop_propagation();
        if !self.valid_paint(&paint, window, cx) || paint.space.cell_at(event.position).is_none() {
            return;
        }
        paint.visit(event.position);
        cx.emit(paint.binding.patch(PatternGridEdit::SetSteps {
            cells: paint.cells.into_iter().collect(),
            enabled: paint.enabled,
        }));
    }

    fn canvas(&self, binding: Rc<PatternBinding>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let viewport = self.viewport.clone();
        let measure = cx.weak_entity();
        let view = cx.weak_entity();
        let scroll = self.scroll;
        let captured = binding.clone();
        canvas(
            move |bounds, window, cx| {
                let mut space = GridSpace::new(bounds, window.rem_size(), scroll, &captured.grid);
                space.clip = bounds.intersect(&window.content_mask().bounds);
                if viewport.replace(Some(space)) != Some(space) {
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |s, cx| {
                            if s.gesture
                                .as_ref()
                                .is_some_and(|paint| Some(paint.space) != s.viewport.get())
                            {
                                s.cancel(cx);
                            }
                            cx.notify();
                        });
                    });
                }
                space
            },
            move |_, space, window, cx| {
                let Some(view) = view.upgrade() else { return };
                let editor = view.read(cx);
                let binding = binding.as_ref();
                let preview = editor
                    .gesture
                    .as_ref()
                    .filter(|paint| paint.space == space && same_binding(&paint.binding, binding))
                    .map(|paint| (paint.enabled, &paint.cells));
                space.paint(&binding.grid, preview, window);
                // Register even before press. A press and release may both be
                // dispatched between paints.
                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_paint(&pointer, cx)
                    {
                        view.update(cx, |s, cx| s.move_paint(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(view) = active_paint(&pointer, cx)
                    {
                        view.update(cx, |s, cx| s.release_paint(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_paint(&pointer, cx)
                    {
                        view.update(cx, |s, cx| s.cancel(cx));
                    }
                });
            },
        )
        .size_full()
    }

    fn row_header() -> Div {
        div()
            .flex()
            .items_center()
            .h(unit(CELL))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .text_size(unit(11.))
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::MEDIUM)
            .child(div().pl(unit(4.)).flex_1().child("Name"))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .w(unit(28.))
                    .border_l_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child("M"),
            )
    }

    fn row(
        &self,
        binding: &Rc<PatternBinding>,
        row: usize,
        space: GridSpace,
        cx: &Context<Self>,
    ) -> Div {
        let pattern = &binding.grid.rows[row];
        let muted = pattern.muted;
        let target = binding.clone();
        let row_name = if pattern.name.is_empty() {
            format!("Pattern {}", row + 1)
        } else {
            pattern.name.clone()
        };
        div()
            .absolute()
            .left_0()
            .top(space.row(row))
            .w_full()
            .h(unit(CELL))
            .flex()
            .items_center()
            .overflow_hidden()
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(if row == self.row {
                rgb(palette::PRIMARY).opacity(0.15)
            } else {
                rgb(inactive_row(row))
            })
            .child(
                div()
                    .debug_selector(move || format!("pattern-row-{row}"))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        Button::new(("pattern-row", row))
                            .ghost()
                            .compact()
                            .size_full()
                            .min_w_0()
                            .px(unit(4.))
                            .justify_start()
                            .accessibility_label(format!("Select {row_name}"))
                            .child(
                                div()
                                    .min_w_0()
                                    .w_full()
                                    .text_size(unit(13.))
                                    .text_color(rgb(0xe5e7eb))
                                    .truncate()
                                    .font_weight(FontWeight::NORMAL)
                                    .child(row_name.clone()),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.row = row;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .w(unit(28.))
                    .flex_none()
                    .border_l_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(
                        div()
                            .debug_selector(move || format!("pattern-row-mute-{row}"))
                            .rounded(unit(3.))
                            .border_1()
                            .border_color(if muted {
                                rgb(0xdc2626)
                            } else {
                                rgba(palette::DIVIDER)
                            })
                            .when(muted, |el| el.bg(rgba(0x991b1bb3)))
                            .child(
                                Button::new(("pattern-row-mute", row))
                                    .ghost()
                                    .compact()
                                    .min_w_0()
                                    .w(unit(14.))
                                    .h(unit(14.))
                                    .p_0()
                                    .disabled(!self.editable)
                                    .toggled(muted)
                                    .accessibility_label(format!(
                                        "{} {row_name}",
                                        if muted { "Unmute" } else { "Mute" }
                                    ))
                                    .child(
                                        div()
                                            .text_size(unit(11.))
                                            .text_color(if muted {
                                                rgb(0xfecaca)
                                            } else {
                                                rgb(palette::MUTED).opacity(0.4)
                                            })
                                            .child("M"),
                                    )
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        if s.valid_binding(&target, cx) {
                                            cx.emit(target.patch(PatternGridEdit::SetRowMute {
                                                row,
                                                muted: !muted,
                                            }));
                                        }
                                    })),
                            ),
                    ),
            )
    }

    fn beat_header(binding: &PatternBinding, space: GridSpace) -> Div {
        let subdiv = binding.grid.subdivisions.max(1);
        let columns = space.columns();
        let end = columns.end.div_ceil(subdiv).min(binding.grid.beats);
        div()
            .relative()
            .overflow_hidden()
            .h(unit(CELL))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .text_size(unit(11.))
            .text_color(rgb(palette::MUTED))
            .children((columns.start / subdiv..end).map(|beat| {
                div()
                    .absolute()
                    .top_0()
                    .left(space.column(beat * subdiv))
                    .w(space.cell_size * subdiv as f32)
                    .h_full()
                    .flex()
                    .items_center()
                    .border_l_1()
                    .border_color(rgb(0x888888))
                    .pl(unit(2.))
                    .child((beat + 1).to_string())
            }))
    }

    fn dimensions(binding: &PatternBinding) -> Div {
        let grid = &binding.grid;
        div()
            .flex()
            .items_center()
            .gap(unit(12.))
            .flex_none()
            .px(unit(12.))
            .h(unit(30.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(quantity("Beats", grid.beats))
            .child(quantity("Sub", grid.subdivisions))
            .child(format!(
                "{} steps",
                grid.beats.saturating_mul(grid.subdivisions)
            ))
    }

    fn score_preview(&self, binding: &PatternBinding, cx: &Context<Self>) -> Div {
        let row = binding.grid.rows.get(self.row);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .h(relative(0.34))
            .min_h(unit(42.))
            .max_h(unit(130.))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .h(unit(28.))
                    .flex_none()
                    .px(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::MUTED))
                            .child("Pattern Score"),
                    )
                    .when_some(row, |header, row| {
                        header.child(
                            div()
                                .min_w_0()
                                .w(unit(112.))
                                .px(unit(6.))
                                .border_1()
                                .border_color(rgb(palette::SURFACE_EDGE))
                                .rounded(unit(4.))
                                .truncate()
                                .child(row.name.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .debug_selector(|| "pattern-row-score".into())
                    .id(SharedString::from(format!(
                        "pattern-row-score-{}-{}",
                        binding.grid.id, self.row
                    )))
                    .overflow_scroll()
                    .flex_1()
                    .min_h_0()
                    .px(unit(12.))
                    .py(unit(4.))
                    .bg(rgb(palette::BACKGROUND))
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(
                        row.map_or("No pattern rows.", |row| row.score.as_str())
                            .to_owned(),
                    ),
            )
    }
}

fn active_paint(view: &WeakEntity<PatternEditor>, cx: &App) -> Option<Entity<PatternEditor>> {
    view.upgrade()
        .filter(|view| view.read(cx).gesture.is_some())
}

fn quantity(label: &'static str, value: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(unit(6.))
        .child(label)
        .child(
            div()
                .min_w(unit(48.))
                .px(unit(6.))
                .rounded(unit(4.))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .child(value.to_string()),
        )
}

impl Render for PatternEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .text_size(unit(13.))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(palette::FOREGROUND));
        let Some(binding) = &self.binding else {
            return root
                .items_center()
                .justify_center()
                .child("No PatternObject selected.");
        };
        let space = self.space(binding, window.rem_size());
        let pressed = binding.clone();
        // Clipping the entire grid at high zoom would make the last rows
        // unreachable. Scroll the outer editor once the pane gets this small.
        let content = root
            .min_h(unit(158.))
            .min_w(unit(270.))
            .child(Self::dimensions(binding))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_scroll(cx.listener(Self::scroll))
                    .child(
                        div()
                            .w(relative(0.25))
                            .min_w(unit(84.))
                            .max_w(unit(200.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .border_r_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .child(Self::row_header())
                            .child(
                                div()
                                    .id(SharedString::from(format!(
                                        "pattern-rows-{}-{}",
                                        binding.grid.id, binding.revision
                                    )))
                                    .relative()
                                    .overflow_hidden()
                                    .flex_1()
                                    .children(
                                        space.rows().map(|row| self.row(binding, row, space, cx)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .pl(unit(12.))
                            .child(Self::beat_header(binding, space))
                            .child(
                                div()
                                    .id("pattern-grid")
                                    .debug_selector(|| "pattern-grid".into())
                                    .track_focus(&self.focus)
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_hidden()
                                    .when(self.editable, |el| el.cursor_pointer())
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |s, event, window, cx| {
                                            s.begin_paint(pressed.clone(), event, window, cx)
                                        }),
                                    )
                                    .child(self.canvas(binding.clone(), cx)),
                            ),
                    ),
            )
            .child(div().flex_none().h(unit(12.)).bg(rgb(palette::SIDEBAR)))
            .child(self.score_preview(binding, cx));
        div().size_full().overflow_hidden().child(
            div()
                .id(SharedString::from(format!(
                    "pattern-viewport-{}",
                    binding.grid.id
                )))
                .debug_selector(|| "pattern-viewport".into())
                .size_full()
                .overflow_scroll()
                .child(content),
        )
    }
}
