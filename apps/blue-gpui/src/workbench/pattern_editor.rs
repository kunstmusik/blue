//! The bottom editor for placed and embedded PatternObjects.
//! Project history owns the data. The view holds row selection, text drafts and a paint preview.
mod dimensions;
mod grid;
mod split;
mod text;

use crate::style::{BlueTypography, TextRole};
pub(crate) use text::PatternTextRequest;

use crate::{
    project::{PatternBinding, ProjectEditor},
    style::{palette, unit},
};
use blue_data::project::{PatternCell, PatternGridEdit, PatternGridPatch, PatternRowChange};
use gpui_kit::{
    base::input::{InputBaseState, InputModeKind},
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};
use grid::{CELL, GridSpace, Scroll, inactive_row, step_enabled, stroke_cells};
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

const ROW_CONTROLS_HEIGHT: f32 = 23.;

pub(crate) struct PatternEditor {
    project: Entity<ProjectEditor>,
    host: AnyWindowHandle,
    inputs_host: AnyWindowHandle,
    binding: Option<Rc<PatternBinding>>,
    editable: bool,
    row: usize,
    scroll: Scroll,
    outer_scroll: ScrollHandle,
    viewport: Rc<Cell<Option<GridSpace>>>,
    focus: FocusHandle,
    gesture: Option<Paint>,
    splits: split::Splits,
    text: text::TextFields,
    dimensions: Option<[dimensions::DimensionInput; 2]>,
    inspector_pending: bool,
    _text_keys: Subscription,
}

pub(super) struct PatternGridRequest {
    pub(super) window: AnyWindowHandle,
    pub(super) binding: Rc<PatternBinding>,
    pub(super) edit: PatternGridEdit,
}

impl EventEmitter<super::score_preview::Request> for PatternEditor {}

impl EventEmitter<PatternGridRequest> for PatternEditor {}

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
    a.document == b.document
        && a.source_row == b.source_row
        && a.live_slot == b.live_slot
        && a.grid.id == b.grid.id
}

// Band edits relocate a surviving Live object. Carry the visible row and
// scroll with its ID, never the authority of a pending edit or gesture.
fn same_view(a: &PatternBinding, b: &PatternBinding) -> bool {
    same_target(a, b)
        || (a.live_slot.is_some()
            && b.live_slot.is_some()
            && a.document == b.document
            && a.grid.id == b.grid.id)
}

fn same_binding(a: &PatternBinding, b: &PatternBinding) -> bool {
    same_target(a, b) && a.revision == b.revision
}

impl PatternEditor {
    pub(crate) fn new(
        project: Entity<ProjectEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        super::listeners::follow_project(cx, &project, |view| view.host, Self::sync_project)
            .detach();
        let mut editor = Self {
            project,
            host: window.window_handle(),
            inputs_host: window.window_handle(),
            binding: None,
            editable: false,
            row: 0,
            scroll: Scroll::default(),
            outer_scroll: ScrollHandle::new(),
            viewport: Default::default(),
            focus: cx.focus_handle(),
            gesture: None,
            splits: split::Splits::new(cx),
            text: text::TextFields::default(),
            dimensions: None,
            inspector_pending: false,
            _text_keys: Self::watch_text_keys(cx),
        };
        editor.sync_project(window, cx);
        editor
    }

    pub(super) fn focus_live_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != window.window_handle() || self.has_draft(cx) {
            return;
        }
        self.sync_project(window, cx);
        self.rehost_inputs(window, cx);
        window.activate_window();
        self.focus_grid(window, cx);
    }

    // A grid press uses the existing geometry for the whole stroke. Only
    // explicit focus transfers should move the viewport back to the grid.
    fn focus_grid(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.host == window.window_handle() {
            self.scroll_outer_to(point(self.outer_scroll.offset().x, px(0.)), cx);
        }
    }

    fn scroll_outer_to(&self, offset: Point<Pixels>, cx: &mut Context<Self>) {
        let max = self.outer_scroll.max_offset();
        let next = point(
            offset.x.clamp(-max.x, px(0.)),
            offset.y.clamp(-max.y, px(0.)),
        );
        if next != self.outer_scroll.offset() {
            self.outer_scroll.set_offset(next);
            cx.notify();
        }
    }

    // Reveal once on keyboard entry. Scrolling while a field stays focused
    // belongs to the user, including the score editor's own text scroll.
    fn reveal_input<M: InputModeKind>(
        &self,
        input: &Entity<InputBaseState<M>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.host != window.window_handle()
            || !window.last_input_was_keyboard()
            || !input.focus_handle(cx).is_focused(window)
        {
            return;
        }
        let viewport = self.outer_scroll.bounds();
        let input = input.read(cx);
        let bounds = input.input_bounds();
        let margin = px(8.) * crate::style::scale(window.rem_size());
        let mut target = bounds.dilate(margin);
        // A narrow detached frame may only fit part of a multiline field.
        // On each oversized axis prefer the active caret to either far edge.
        let caret = input
            .prepaint_caret_geometry()
            .map(|geometry| geometry.cursor_bounds())
            .unwrap_or_else(|| Bounds::new(bounds.origin, size(px(0.), px(0.))))
            .dilate(margin);
        if target.size.width > viewport.size.width {
            target.origin.x = caret.origin.x;
            target.size.width = caret.size.width;
        }
        if target.size.height > viewport.size.height {
            target.origin.y = caret.origin.y;
            target.size.height = caret.size.height;
        }
        let delta = point(
            (viewport.left() - target.left()).max(px(0.))
                + (viewport.right() - target.right()).min(px(0.)),
            (viewport.top() - target.top()).max(px(0.))
                + (viewport.bottom() - target.bottom()).min(px(0.)),
        );
        self.scroll_outer_to(self.outer_scroll.offset() + delta, cx);
    }

    pub(super) fn set_host(&mut self, host: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.host != host {
            self.host = host;
            self.viewport.set(None);
            self.splits.clear_frames();
            self.invalidate_text_requests();
            self.cancel(cx);
            cx.notify();
        }
    }

    pub(super) fn rehost_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Native transfers settle drafts before Kit's window-bound inputs move.
        if self.inputs_host != window.window_handle() && !self.has_draft(cx) {
            self.inputs_host = window.window_handle();
            self.sync_dimensions(false, window, cx);
            self.sync_text(false, window, cx);
            cx.notify();
        }
    }

    pub(super) fn sync_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let next = project.inspected_pattern();
        let editable = next.is_some() && project.can_set_range(cx);
        let previous = self.binding.as_deref();
        let next_ref = next.as_deref();
        // Returning to the same source can replace its binding without an edit.
        let changed = match (&self.binding, &next) {
            (None, None) => false,
            (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
            _ => true,
        };
        if !changed && self.editable == editable {
            return;
        }
        let same_placement = previous.zip(next_ref).is_some_and(|(a, b)| same_view(a, b));
        let previous_row = self.row;
        let row_change = previous
            .zip(next_ref)
            .filter(|(old, new)| {
                same_placement && old.revision.checked_add(1) == Some(new.revision)
            })
            .and_then(|(_, next)| next.rows_changed.as_ref());
        let selected_removed =
            matches!(row_change, Some(PatternRowChange::Removed { row }) if *row == previous_row);
        if changed && !same_placement {
            self.row = 0;
            self.scroll = Scroll::default();
            self.outer_scroll = ScrollHandle::new();
        }
        if let Some(next) = next_ref {
            self.row = row_change
                .map_or(self.row, |change| row_after_change(self.row, change))
                .min(next.grid.rows.len().saturating_sub(1));
            if row_change.is_some() && (previous_row != self.row || selected_removed) {
                self.reveal_row(next, window.rem_size());
            }
        }
        let retain_text = same_placement
            && !selected_removed
            && (previous_row == self.row || row_change.is_some());
        self.binding = next;
        self.editable = editable;
        if changed {
            self.sync_dimensions(same_placement, window, cx);
            self.sync_text(retain_text, window, cx);
        }
        self.cancel(cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn selected_row(&self) -> Option<usize> {
        (self.row < self.binding.as_ref()?.grid.rows.len()).then_some(self.row)
    }

    fn reveal_row(&mut self, binding: &PatternBinding, rem: Pixels) {
        let space = self.space(binding, rem);
        let span = f64::from(space.bounds.size.height / space.cell_size);
        if span == 0. {
            return;
        }
        let row = self.row as f64;
        if row < space.scroll.rows {
            self.scroll.rows = row;
        } else if row + 1. > space.scroll.rows + span {
            self.scroll.rows = (row + 1. - span).max(0.);
        } else {
            self.scroll.rows = space.scroll.rows;
        }
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let active = self.gesture.take().is_some();
        let split = self.splits.cancel();
        if active || split {
            cx.notify();
        }
        active || split
    }

    pub(in crate::workbench) fn reset_splits(&mut self, cx: &mut Context<Self>) {
        self.splits.reset();
        cx.notify();
    }

    pub(super) fn grid_request_patch(
        &self,
        request: &PatternGridRequest,
        cx: &App,
    ) -> Option<PatternGridPatch> {
        let binding = self.binding.as_ref()?;
        let current = self.project.read(cx).inspected_pattern()?;
        (self.host == request.window
            && Rc::ptr_eq(binding, &request.binding)
            && Rc::ptr_eq(binding, &current))
        .then(|| binding.patch(request.edit.clone()))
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
        if self.has_draft(cx) {
            // Settling a field can change the revision used for hit testing.
            // Require a fresh press once its commit has been processed.
            self.request_text_commit(cx);
            cx.stop_propagation();
            return;
        }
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
        cx.emit(PatternGridRequest {
            window: window.window_handle(),
            binding: paint.binding,
            edit: PatternGridEdit::SetSteps {
                cells: paint.cells.into_iter().collect(),
                enabled: paint.enabled,
            },
        });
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
            .blue_text(TextRole::Subheadline)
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
        let row_name = self.row_name(row, &pattern.name, cx);
        let accessible_name = if row_name.is_empty() {
            format!("pattern {}", row + 1)
        } else {
            row_name.clone()
        };
        let selection = binding.clone();
        let name = self.inline_name(row).map_or_else(
            || {
                Button::new(("pattern-row", row))
                    .ghost()
                    .compact()
                    .size_full()
                    .min_w_0()
                    .px(unit(4.))
                    .justify_start()
                    .accessibility_label(format!("Select {accessible_name}"))
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .blue_text(TextRole::Body)
                            .text_color(rgb(crate::style::palette::PATTERN_LABEL))
                            .truncate()
                            .font_weight(FontWeight::NORMAL)
                            .child(row_name.clone()),
                    )
                    .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| {
                        s.request_row(&selection, row, event.click_count() > 1, cx);
                    }))
                    .into_any_element()
            },
            |input| self.inline_name_input(input, cx).into_any_element(),
        );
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
                    .child(name),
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
                                rgb(crate::style::palette::PATTERN_MUTE_EDGE)
                            } else {
                                rgba(palette::DIVIDER)
                            })
                            .when(muted, |el| {
                                el.bg(rgba(crate::style::palette::PATTERN_MUTED))
                            })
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
                                        "{} {accessible_name}",
                                        if muted { "Unmute" } else { "Mute" }
                                    ))
                                    .child(
                                        div()
                                            .blue_text(TextRole::Subheadline)
                                            .text_color(if muted {
                                                rgb(crate::style::palette::PATTERN_MUTED_LABEL)
                                            } else {
                                                rgb(palette::MUTED).opacity(0.4)
                                            })
                                            .child("M"),
                                    )
                                    .on_click(cx.listener(move |s, _, window, cx| {
                                        if s.valid_binding(&target, cx) {
                                            cx.emit(PatternGridRequest {
                                                window: window.window_handle(),
                                                binding: target.clone(),
                                                edit: PatternGridEdit::SetRowMute {
                                                    row,
                                                    muted: !muted,
                                                },
                                            });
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
            .blue_text(TextRole::Subheadline)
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
                    .border_color(rgb(crate::style::palette::PATTERN_EDGE))
                    .pl(unit(2.))
                    .child((beat + 1).to_string())
            }))
    }

    fn row_controls(&self, binding: &Rc<PatternBinding>, cx: &Context<Self>) -> Div {
        let row = self.row;
        let count = binding.grid.rows.len();
        let disabled = !self.editable || self.inspector_pending;
        let controls = [
            (
                "pattern-row-up",
                "Push Up",
                IconName::ChevronUp,
                (row > 0 && row < count).then(|| PatternGridEdit::MoveRow { row, to: row - 1 }),
            ),
            (
                "pattern-row-down",
                "Push Down",
                IconName::ChevronDown,
                (row + 1 < count).then_some(PatternGridEdit::MoveRow { row, to: row + 1 }),
            ),
            (
                "pattern-row-add",
                "Add Pattern",
                IconName::Plus,
                Some(PatternGridEdit::AddRow {}),
            ),
            (
                "pattern-row-remove",
                "Remove Pattern",
                IconName::Minus,
                (row < count).then_some(PatternGridEdit::RemoveRow { row }),
            ),
        ];
        div()
            .flex()
            .flex_none()
            .h(unit(ROW_CONTROLS_HEIGHT))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(
                controls
                    .into_iter()
                    .enumerate()
                    .map(|(index, (id, label, icon, op))| {
                        let binding = binding.clone();
                        div()
                            .debug_selector(move || id.into())
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(index < 3, |el| {
                                el.border_r_1().border_color(rgba(palette::DIVIDER))
                            })
                            .child(
                                // A release after undo or row selection must not
                                // route the press to a different row.
                                Button::new(SharedString::from(format!(
                                    "{id}-{}-{}-{row}",
                                    binding.grid.id, binding.revision
                                )))
                                .ghost()
                                .compact()
                                .rounded_none()
                                .size_full()
                                .min_w_0()
                                .p_0()
                                .disabled(disabled || op.is_none())
                                .accessibility_label(label)
                                .tooltip(label)
                                .child(
                                    Icon::new(icon)
                                        .size(unit(14.))
                                        .text_color(rgb(palette::MUTED)),
                                )
                                .on_click(cx.listener(
                                    move |editor, _, _, cx| {
                                        if let Some(op) = &op {
                                            editor.request_grid_edit(&binding, op.clone(), cx);
                                        }
                                    },
                                )),
                            )
                    }),
            )
    }
}

fn row_after_change(selected: usize, change: &PatternRowChange) -> usize {
    match *change {
        PatternRowChange::Inserted { row } if selected >= row => selected + 1,
        PatternRowChange::Removed { row } if selected > row => selected - 1,
        PatternRowChange::Moved { row, to } if selected == row => to,
        PatternRowChange::Moved { row, to } if row < selected && selected <= to => selected - 1,
        PatternRowChange::Moved { row, to } if to <= selected && selected < row => selected + 1,
        _ => selected,
    }
}

fn active_paint(view: &WeakEntity<PatternEditor>, cx: &App) -> Option<Entity<PatternEditor>> {
    view.upgrade()
        .filter(|view| view.read(cx).gesture.is_some())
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
            .blue_text(TextRole::Body)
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
        let row_labels = div()
            .h_full()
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
                    .children(space.rows().map(|row| self.row(binding, row, space, cx))),
            )
            .child(self.row_controls(binding, cx));
        let grid_area = div()
            .flex()
            .flex_col()
            .h_full()
            .overflow_hidden()
            .pl(unit(4.))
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
            )
            .child(div().flex_none().h(unit(ROW_CONTROLS_HEIGHT)));
        let top = self
            .splits
            .score_container(row_labels, grid_area, window, cx);
        let bottom = self.score_fields(window, cx);
        // Clipping the entire grid at high zoom would make the last rows
        // unreachable. Scroll the outer editor once the pane gets this small.
        let content = root
            .min_h(unit(181.))
            .min_w(unit(270.))
            .child(self.dimension_controls(binding, window, cx))
            .child(self.splits.layers_container(top, bottom, window, cx));
        div().size_full().overflow_hidden().child(
            div()
                .id(SharedString::from(format!(
                    "pattern-viewport-{}",
                    binding.grid.id
                )))
                .debug_selector(|| "pattern-viewport".into())
                .size_full()
                .overflow_scroll()
                .track_scroll(&self.outer_scroll)
                .child(content),
        )
    }
}
