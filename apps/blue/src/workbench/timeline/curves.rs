//! Score automation display, point hit maps and detached editing.
mod editing;
#[cfg(test)]
mod editing_tests;
mod geometry;
mod readout;
#[cfg(test)]
pub(super) mod tests;

use super::*;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::{AutomationParameter, AutomationRangeLine};
use editing::{LineEditor, LineVisual, PressFrame, RowSpace};
use geometry::{CurveSpace, Geometry, Handle};
use gpui_kit::component::ActiveTheme;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum ScoreMode {
    #[default]
    Score,
    SingleLine,
    MultiLine,
}

#[derive(Clone)]
pub(super) struct CurveLine {
    pub(super) parameter: Rc<AutomationParameter>,
    pub(super) selected: bool,
}

impl CurveLine {
    fn same_presentation(&self, other: &Self) -> bool {
        let a = &self.parameter;
        let b = &other.parameter;
        self.selected == other.selected
            && a.owner == b.owner
            && a.id == b.id
            && a.color == b.color
            && a.min == b.min
            && a.max == b.max
            && a.unit == b.unit
            && a.resolution == b.resolution
            && a.curve == b.curve
            && a.fixed == b.fixed
            && a.points == b.points
    }
}

type CurvePointer = Rc<Cell<Option<(AnyWindowHandle, Point<Pixels>)>>>;

#[derive(Default)]
pub(super) struct CurveDisplay {
    pub(super) mode: ScoreMode,
    pub(super) editor: LineEditor,
    rows: HashMap<String, Rc<[CurveLine]>>,
    cache: Rc<RefCell<CurveCache>>,
    pointer: CurvePointer,
    #[cfg(test)]
    hovered: Rc<Cell<Option<usize>>>,
}

#[derive(Default)]
struct CurveCache {
    rows: HashMap<String, Rc<RowDrawing>>,
    #[cfg(test)]
    builds: usize,
}

struct RowDrawing {
    lines: Rc<[CurveLine]>,
    space: CurveSpace,
    origin: Point<Pixels>,
    mode: ScoreMode,
    paths: Vec<LineDrawing>,
    preview: LineVisual,
    multi: Option<super::multi::CurvePreviews>,
}

struct LineDrawing {
    geometry: Geometry,
    path: Option<Path>,
}

#[derive(Default)]
pub(super) struct CurveFrame {
    visible: RefCell<Vec<VisibleRow>>,
    hovered: RefCell<Option<PointHit>>,
    revision: Option<(String, u32)>,
    scroll: ScrollHandle,
}

struct VisibleRow {
    id: String,
    space: RowSpace,
    drawing: Rc<RowDrawing>,
}

struct PointHit {
    line: Rc<AutomationParameter>,
    index: usize,
    center: Point<Pixels>,
    value: (f64, f64),
}

impl CurveDisplay {
    pub(super) fn replace_catalog(&mut self, catalog: &Catalog) {
        let mut previous = std::mem::take(&mut self.rows);
        for (id, lines) in catalog.curve_rows() {
            if lines.is_empty() {
                continue;
            }
            let lines = match previous.remove(id) {
                Some(old)
                    if old.len() == lines.len()
                        && old.iter().zip(&lines).all(|(a, b)| a.same_presentation(b)) =>
                {
                    old
                }
                _ => Rc::from(lines),
            };
            self.rows.insert(id.to_owned(), lines);
        }
        self.editor.retain_target(&self.rows);
    }

    pub(super) fn clear_pointer(&self) {
        self.pointer.set(None);
    }

    #[cfg(test)]
    pub(super) fn builds(&self) -> usize {
        self.cache.borrow().builds
    }

    pub(super) fn range_lines(&self, row: &str) -> Vec<AutomationRangeLine> {
        self.rows
            .get(row)
            .into_iter()
            .flat_map(|lines| lines.iter())
            .map(|line| AutomationRangeLine {
                owner: line.parameter.owner.clone(),
                id: line.parameter.id.clone(),
            })
            .collect()
    }

    pub(super) fn layer(
        &self,
        layer: &LayerKey,
        axis: Axis,
        frame: &Rc<CurveFrame>,
        multi: Option<super::multi::CurvePreviews>,
        cx: &Context<Timeline>,
    ) -> Option<impl IntoElement + use<>> {
        let id = layer.to_opaque_id();
        let lines = self.rows.get(&id)?.clone();
        let frame = frame.clone();
        let paint_frame = frame.clone();
        let timeline = cx.weak_entity();
        let selected = (self.mode == ScoreMode::SingleLine)
            .then(|| lines.iter().find(|line| line.selected))
            .flatten()
            .map(|line| line.parameter.clone());
        let visual = selected
            .as_ref()
            .map_or_else(LineVisual::default, |line| self.editor.visual(&id, line));
        let capturing = self.editor.active();
        let cache = self.cache.clone();
        let pointer = self.pointer.clone();
        let mode = self.mode;
        Some(
            canvas(
                move |row, window, _| {
                    let clip = row.intersect(&window.content_mask().bounds);
                    if clip.size.width <= px(0.) || clip.size.height <= px(0.) {
                        return None;
                    }
                    let space = CurveSpace::new(axis, row, clip, window.rem_size());
                    let mut cache = cache.borrow_mut();
                    let drawing = cache.row(&id, lines, space, row.origin, mode, (&visual, multi));
                    let row_space = RowSpace {
                        axis,
                        curve: space,
                        origin: row.origin,
                        clip,
                    };
                    let press = selected.zip(frame.revision.as_ref()).map(
                        |(line, (document, revision))| {
                            let frame = PressFrame {
                                row: row_space,
                                host: window.window_handle(),
                                document: document.clone(),
                                revision: *revision,
                                layer: id.clone(),
                                line,
                                viewport: frame.scroll.bounds(),
                                scroll: frame.scroll.offset(),
                            };
                            (frame, window.insert_hitbox(clip, HitboxBehavior::Normal))
                        },
                    );
                    let position = pointer_in_window(&pointer, window);
                    let hovered = position.and_then(|p| drawing.hit(p, clip)).map(|hit| {
                        let radius = hit_radius(space.rem);
                        let bounds = Bounds::new(
                            hit.center - point(radius, radius),
                            size(radius * 2., radius * 2.),
                        )
                        .intersect(&clip);
                        (hit, window.insert_hitbox(bounds, HitboxBehavior::Normal))
                    });
                    frame.visible.borrow_mut().push(VisibleRow {
                        id,
                        space: row_space,
                        drawing: drawing.clone(),
                    });
                    Some((drawing, clip, hovered, press, visual))
                },
                move |_, drawing, window, _| {
                    if let Some((drawing, clip, hovered, press, visual)) = drawing {
                        if let Some((frame, hitbox)) = press {
                            let view = timeline.clone();
                            let input = drawing.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if phase == DispatchPhase::Bubble
                                        && matches!(
                                            event.button,
                                            MouseButton::Left | MouseButton::Right
                                        )
                                        && hitbox.is_hovered(window)
                                    {
                                        if !capturing {
                                            let point = input
                                                .hit(event.position, frame.row.clip)
                                                .map(|hit| hit.index);
                                            Timeline::press_curve(
                                                &view,
                                                frame.clone(),
                                                point,
                                                event,
                                                window,
                                                cx,
                                            );
                                        }
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            );
                        }
                        let hovered =
                            (!capturing)
                                .then_some(hovered)
                                .flatten()
                                .and_then(|(hit, hitbox)| {
                                    if !hitbox.is_hovered(window) {
                                        return None;
                                    }
                                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                                    let index = hit.index;
                                    paint_frame.hovered.replace(Some(hit));
                                    Some(index)
                                });
                        let active = visual
                            .point
                            .and_then(|index| drawing.active_point(index, clip));
                        let highlighted = active.as_ref().map(|hit| hit.index).or(hovered);
                        if let Some(active) = active {
                            paint_frame.hovered.replace(Some(active));
                        }
                        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                            drawing.paint(highlighted, visual.span, window);
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    pub(super) fn overlay(
        &self,
        frame: Rc<CurveFrame>,
        cx: &Context<Timeline>,
    ) -> impl IntoElement + use<> {
        let cache = self.cache.clone();
        let pointer = self.pointer.clone();
        #[cfg(test)]
        let hovered = self.hovered.clone();
        let timeline = cx.weak_entity();
        let mode = self.mode;
        deferred(
            canvas(
                move |_, _, _| {
                    cache.borrow_mut().retain_visible(&frame);
                    (frame, pointer)
                },
                move |_, (frame, pointer), window, cx| {
                    // Only the owning row's accepted hitbox can publish the
                    // point. The deferred label must honor occluding surfaces.
                    let hit = frame.hovered.take();
                    #[cfg(test)]
                    hovered.set(hit.as_ref().map(|hit| hit.index));
                    if mode != ScoreMode::SingleLine {
                        return;
                    }
                    if let Some(hit) = hit {
                        readout::paint(&hit, window, cx);
                    }
                    editing::capture(&frame, &timeline, window);
                    let handle = window.window_handle();
                    let weak = timeline.clone();
                    let mouse = pointer.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture
                            || !weak.upgrade().is_some_and(|view| {
                                let view = view.read(cx);
                                view.curves.mode == ScoreMode::SingleLine
                                    && !view.curves.editor.active()
                                    && view.automation_quiet_for_follow()
                                    && view.curve_host(window, cx)
                            })
                        {
                            return;
                        }
                        let previous = pointer_in_window(&mouse, window).and_then(|p| frame.hit(p));
                        mouse.set(Some((handle, event.position)));
                        let next = frame.hit(event.position);
                        if !same_hit(previous, next) {
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    });
                    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture
                            && pointer.get().is_some_and(|p| p.0 == handle)
                        {
                            pointer.set(None);
                            let _ = timeline.update(cx, |_, cx| cx.notify());
                        }
                    });
                },
            )
            .absolute()
            .size(px(0.)),
        )
    }
}

fn pointer_in_window(
    pointer: &Cell<Option<(AnyWindowHandle, Point<Pixels>)>>,
    window: &Window,
) -> Option<Point<Pixels>> {
    let (handle, pos) = pointer.get()?;
    if handle != window.window_handle() {
        return None;
    }
    if !window.is_window_active() {
        pointer.set(None);
        return None;
    }
    Some(pos)
}

fn same_hit(a: Option<PointHit>, b: Option<PointHit>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            Rc::ptr_eq(&a.line, &b.line) && a.index == b.index && a.center == b.center
        }
        _ => false,
    }
}

impl CurveFrame {
    pub(super) fn new(transport: Option<&Transport>, scroll: &ScrollHandle) -> Self {
        Self {
            revision: transport.map(|t| (t.patch.document.clone(), t.patch.revision)),
            scroll: scroll.clone(),
            ..Self::default()
        }
    }

    fn hit(&self, pointer: Point<Pixels>) -> Option<PointHit> {
        self.visible
            .borrow()
            .iter()
            .find_map(|row| row.drawing.hit(pointer, row.space.clip))
    }
}

impl CurveCache {
    fn row(
        &mut self,
        id: &str,
        lines: Rc<[CurveLine]>,
        space: CurveSpace,
        origin: Point<Pixels>,
        mode: ScoreMode,
        (visual, multi): (&LineVisual, Option<super::multi::CurvePreviews>),
    ) -> Rc<RowDrawing> {
        if let Some(row) = self.rows.get(id)
            && Rc::ptr_eq(&row.lines, &lines)
            && row.space == space
            && row.origin == origin
            && row.mode == mode
            && row.preview.same_geometry(visual)
            && match (&row.multi, &multi) {
                (None, None) => true,
                (Some(old), Some(new)) => Rc::ptr_eq(old, new),
                _ => false,
            }
        {
            return row.clone();
        }
        #[cfg(test)]
        {
            self.builds += 1;
        }
        let paths = lines
            .iter()
            .map(|line| {
                let handles = mode == ScoreMode::MultiLine
                    || (mode == ScoreMode::SingleLine && line.selected);
                let points = multi
                    .as_ref()
                    .and_then(|lines| lines.get(&line.parameter.id))
                    .map_or_else(
                        || {
                            if line.selected {
                                visual.points(&line.parameter)
                            } else {
                                &line.parameter.points
                            }
                        },
                        |points| points.as_slice(),
                    );
                let geometry = space.preview_geometry(&line.parameter, points, handles);
                let path = stroke(&geometry, origin, space.rem);
                LineDrawing { geometry, path }
            })
            .collect();
        let row = Rc::new(RowDrawing {
            lines,
            space,
            origin,
            mode,
            paths,
            preview: visual.clone(),
            multi,
        });
        self.rows.insert(id.to_owned(), row.clone());
        row
    }

    fn retain_visible(&mut self, frame: &CurveFrame) {
        let visible = frame.visible.borrow();
        let ids: HashSet<_> = visible.iter().map(|row| row.id.as_str()).collect();
        self.rows.retain(|id, _| ids.contains(id.as_str()));
    }
}

fn stroke(geometry: &Geometry, origin: Point<Pixels>, rem: Pixels) -> Option<Path> {
    let (head, tail) = geometry.stroke.split_first()?;
    if tail.is_empty() {
        return None;
    }
    let mut path = PathBuilder::stroke(px(2. * crate::style::scale(rem)));
    path.move_to(origin + *head);
    for &pos in tail {
        path.line_to(origin + pos);
    }
    path.build().ok()
}

impl RowDrawing {
    fn hit(&self, pointer: Point<Pixels>, clip: Bounds<Pixels>) -> Option<PointHit> {
        if self.mode != ScoreMode::SingleLine || !clip.contains(&pointer) {
            return None;
        }
        let (line, drawing) = self
            .lines
            .iter()
            .zip(&self.paths)
            .find(|(line, _)| line.selected)?;
        let radius = hit_radius(self.space.rem);
        let local = pointer - self.origin;
        let mut closest = None;
        let mut best = f32::from(radius).powi(2);
        let handles = &drawing.geometry.handles;
        let first = handles.partition_point(|handle| handle.center.x < local.x - radius);
        for &Handle { index, center } in &handles[first..] {
            if center.x > local.x + radius {
                break;
            }
            let delta = local - center;
            let distance = f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2);
            if distance <= best {
                best = distance;
                closest = Some(PointHit {
                    line: line.parameter.clone(),
                    index,
                    center: self.origin + center,
                    value: self.preview.points(&line.parameter)[index],
                });
            }
        }
        closest
    }

    fn active_point(&self, index: usize, clip: Bounds<Pixels>) -> Option<PointHit> {
        let line = &self.lines.iter().find(|line| line.selected)?.parameter;
        let value = *self.preview.points(line).get(index)?;
        let center = self.origin + self.space.point(line, value);
        clip.contains(&center).then(|| PointHit {
            line: line.clone(),
            index,
            center,
            value,
        })
    }

    fn paint(&self, hovered: Option<usize>, span: Option<editing::Span>, window: &mut Window) {
        let pass = |active, window: &mut Window| {
            for (line, drawing) in self.lines.iter().zip(&self.paths) {
                if (self.mode == ScoreMode::SingleLine && line.selected) != active {
                    continue;
                }
                let color = line_color(line.parameter.color, active);
                if let Some(path) = &drawing.path {
                    window.paint_path(path.clone(), color);
                }
            }
        };
        pass(false, window);
        pass(true, window);
        let scale = crate::style::scale(self.space.rem);
        for (line, drawing) in self.lines.iter().zip(&self.paths) {
            let active = self.mode == ScoreMode::SingleLine && line.selected;
            let color = line_color(line.parameter.color, active);
            for handle in &drawing.geometry.handles {
                let rim = if active && hovered == Some(handle.index) {
                    rgb(crate::style::palette::CURVE_ALERT)
                } else {
                    color
                };
                let center = self.origin + handle.center;
                circle(center, px(4. * scale), rim, window);
                if !active
                    || !span.is_some_and(|span| {
                        span.contains(self.preview.points(&line.parameter)[handle.index].0)
                    })
                {
                    circle(
                        center,
                        px(2.5 * scale),
                        rgb(crate::style::palette::CURVE_POINT),
                        window,
                    );
                }
            }
        }
    }
}

fn hit_radius(rem: Pixels) -> Pixels {
    px(4. * crate::style::scale(rem))
}

fn circle(center: Point<Pixels>, radius: Pixels, color: Rgba, window: &mut Window) {
    let origin = center - point(radius, radius);
    let bounds = Bounds::new(origin, size(radius * 2., radius * 2.));
    window.paint_quad(fill(bounds, color).corner_radii(radius));
}

fn line_color(color: Option<i64>, active: bool) -> Rgba {
    let packed = color.map_or(palette::CURVE_DEFAULT, |color| color as u32 & 0xffffff);
    if active {
        return rgb(packed);
    }
    let scale = |shift: u32| ((packed >> shift & 255) as f32 * 0.65).round() as u32;
    rgb((scale(16) << 16) | (scale(8) << 8) | scale(0))
}

impl Timeline {
    pub(super) fn placement_mode(&self) -> bool {
        self.curves.mode == ScoreMode::Score
    }

    pub(super) fn curve_host_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        if self.curves.pointer.get().is_some_and(|p| Some(p.0) != host) {
            self.curves.clear_pointer();
            cx.notify();
        }
    }

    pub(super) fn curve_host(&self, window: &Window, cx: &App) -> bool {
        self.owner
            .upgrade()
            .and_then(|owner| owner.read(cx).timeline_host(cx))
            == Some(window.window_handle())
    }

    pub(super) fn mode_button_group(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::base::A11yDisabledExt as _;
        div()
            .flex()
            .flex_none()
            .overflow_hidden()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::DIVIDER))
            .children(
                [
                    (ScoreMode::Score, "score", "Score"),
                    (ScoreMode::SingleLine, "single-line", "Single Line"),
                    (ScoreMode::MultiLine, "multi-line", "Multi Line"),
                ]
                .map(|(mode, id, caption)| {
                    let selected = self.curves.mode == mode;
                    div()
                        .id(SharedString::from(format!("score-mode-{id}")))
                        .debug_selector(move || format!("score-mode-{id}"))
                        .role(accesskit::Role::Button)
                        .aria_label(caption)
                        .aria_toggled(if selected {
                            accesskit::Toggled::True
                        } else {
                            accesskit::Toggled::False
                        })
                        .focusable()
                        .tab_stop(true)
                        .border(unit(2.))
                        .border_color(transparent_black())
                        .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                        .flex()
                        .items_center()
                        .h(unit(19.))
                        .px(unit(6.))
                        .blue_text(TextRole::Callout)
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(rgba(palette::SELECTION))
                                .text_color(rgb(palette::FOREGROUND))
                                .underline()
                                .font_weight(FontWeight::NORMAL)
                        })
                        .when(!selected, |el| {
                            el.text_color(rgb(palette::MUTED)).hover(|style| {
                                style
                                    .bg(rgb(palette::HOVER))
                                    .text_color(rgb(palette::FOREGROUND))
                            })
                        })
                        .on_click(cx.listener(
                            move |this, event: &gpui_kit::ClickEvent, window, cx| {
                                let previous = this.curves.mode;
                                this.set_score_mode(mode, window, cx);
                                // A pointer switch returns shortcuts (including Paste) to
                                // the Score. Keyboard traversal stays on the button.
                                if previous != this.curves.mode && !event.is_keyboard() {
                                    window.focus(&this.surface_focus(), cx);
                                }
                            },
                        ))
                        .child(caption)
                        // Register the same focus bounds as Kit's other toolbar controls.
                        .a11y_disabled(false)
                }),
            )
    }

    fn set_score_mode(&mut self, mode: ScoreMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.curves.mode == mode || !self.curve_host(window, cx) {
            return;
        }
        self.curves.mode = mode;
        self.curves.editor.reset();
        self.reset_multi_line(cx);
        self.curves.clear_pointer();
        self.cancel_placement(cx);
        self.cancel_automation(cx);
        self.open_menu_axis(window, cx);
        if self.placement_mode() {
            self.revalidate_paste_target();
        }
        cx.notify();
    }
}
