//! Pointer previews belong to one placement, parameter, window and plot.
use super::*;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
struct Plot {
    area: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
}

impl Plot {
    fn new(area: Bounds<Pixels>, window: &Window) -> Option<Self> {
        let rem = window.rem_size();
        let inset = unit(6.).to_pixels(rem);
        let size = size(area.size.width - inset * 2., area.size.height - inset * 2.);
        let bounds = Bounds::new(area.origin + point(inset, inset), size);
        (bounds.size.width > px(0.) && bounds.size.height > px(0.)).then_some(Self {
            area: bounds,
            rem,
            viewport: window.viewport_size(),
        })
    }

    fn point(self, parameter: &MachineParameter, position: Point<Pixels>) -> ScoreLinePoint {
        let x = ((position.x - self.area.left()) / self.area.size.width).clamp(0., 1.);
        let phase =
            f64::from(((self.area.bottom() - position.y) / self.area.size.height).clamp(0., 1.));
        let span = parameter.max - parameter.min;
        let y = if span.is_finite() {
            parameter.min + span * phase
        } else {
            parameter.min * (1. - phase) + parameter.max * phase
        };
        ScoreLinePoint {
            x: f64::from(x),
            y: y.clamp(parameter.min, parameter.max),
        }
    }

    fn position(self, parameter: &MachineParameter, value: &ScoreLinePoint) -> Point<Pixels> {
        let span = parameter.max - parameter.min;
        let fraction = if span.is_infinite() {
            (value.y * 0.5 - parameter.min * 0.5) / (parameter.max * 0.5 - parameter.min * 0.5)
        } else if span > 0. {
            (value.y - parameter.min) / span
        } else {
            0.5
        };
        self.area.origin
            + point(
                self.area.size.width * value.x.clamp(0., 1.) as f32,
                self.area.size.height * (1. - fraction.clamp(0., 1.) as f32),
            )
    }

    fn hit(
        self,
        parameter: &MachineParameter,
        points: &[ScoreLinePoint],
        position: Point<Pixels>,
    ) -> Option<usize> {
        let radius = f32::from(unit(7.).to_pixels(self.rem));
        points
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                let delta = self.position(parameter, value) - position;
                let distance = f32::from(delta.x).hypot(f32::from(delta.y));
                (distance <= radius).then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }
}

pub(super) struct Drag {
    scope: Scope,
    parameter: String,
    owner: Rc<()>,
    plot: Plot,
    press: Point<Pixels>,
    point: usize,
    inserted: bool,
    original_point: ScoreLinePoint,
    preview: Vec<ScoreLinePoint>,
    _activation: Subscription,
    _blur: Subscription,
}

fn ensure_points(
    parameter: &MachineParameter,
    mut points: Vec<ScoreLinePoint>,
) -> Vec<ScoreLinePoint> {
    match points.as_slice() {
        [] => {
            let y = parameter.value.clamp(parameter.min, parameter.max);
            points.extend([ScoreLinePoint { x: 0., y }, ScoreLinePoint { x: 1., y }]);
        }
        &[ScoreLinePoint { x, y }] if x < 1. => points.push(ScoreLinePoint { x: 1., y }),
        &[ScoreLinePoint { y, .. }] => points.insert(0, ScoreLinePoint { x: 0., y }),
        _ => {}
    }
    points
}

fn insert_point(
    points: &mut Vec<ScoreLinePoint>,
    mut value: ScoreLinePoint,
    curve: Option<&AutomationCurve>,
    parameter: &MachineParameter,
) -> usize {
    let index = points.partition_point(|p| p.x < value.x);
    if let Some(curve) = curve {
        value.y = match (
            index.checked_sub(1).and_then(|i| points.get(i)),
            points.get(index),
        ) {
            (_, Some(after)) if after.x == value.x => after.y,
            (Some(before), Some(after)) => {
                curve.between((before.x, before.y), (after.x, after.y), value.x)
            }
            (Some(adjacent), None) | (None, Some(adjacent)) => adjacent.y,
            (None, None) => parameter.value,
        }
        .clamp(parameter.min, parameter.max);
    }
    points.insert(index, value);
    index
}

fn move_point(points: &mut [ScoreLinePoint], index: usize, mut value: ScoreLinePoint) {
    value.x = if index == 0 {
        0.
    } else if index + 1 == points.len() {
        1.
    } else {
        value.x.clamp(points[index - 1].x, points[index + 1].x)
    };
    points[index] = value;
}

impl Draft {
    fn curve(&self, cx: &App) -> AutomationCurve {
        AutomationCurve::from_snapshot(&self.curve, &self.resolution.read(cx).value())
    }

    fn graph_points(&self, cx: &App) -> std::borrow::Cow<'_, [ScoreLinePoint]> {
        let text = self.points.read(cx).text();
        let points = if text != self.clean_points.as_str() {
            parse(&text.to_string()).ok()
        } else {
            None
        };
        let points = points.map_or_else(
            || std::borrow::Cow::Borrowed(self.parameter.points.as_slice()),
            std::borrow::Cow::Owned,
        );
        if self.enabled && points.len() < 2 {
            std::borrow::Cow::Owned(ensure_points(&self.parameter, points.into_owned()))
        } else {
            points
        }
    }

    fn replace_points(&self, points: Vec<ScoreLinePoint>) -> MachineEdit {
        MachineEdit::SetAutomation {
            parameter: self.parameter.id.clone(),
            enabled: self.parameter.enabled,
            resolution: self.parameter.resolution.clone(),
            curve: self.parameter.curve.clone(),
            points,
        }
    }
}

impl SoundObjectEditor {
    fn envelope_draft(&self) -> Option<&Draft> {
        let state = self.machine.as_ref()?;
        (state.tab == Tab::Automation).then_some(state.automation.as_ref()?)
    }

    fn envelope_draft_mut(&mut self) -> Option<&mut Draft> {
        let state = self.machine.as_mut()?;
        (state.tab == Tab::Automation).then_some(state.automation.as_mut()?)
    }

    pub(in crate::workbench::sound_object_editor) fn cancel_machine_automation_drag(
        &mut self,
    ) -> bool {
        self.machine
            .as_mut()
            .and_then(|state| state.automation.as_mut())
            .is_some_and(Draft::cancel_drag)
    }

    pub(in crate::workbench::sound_object_editor) fn cancel_focused_machine_automation(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.host == window.window_handle()
            && self
                .envelope_draft()
                .is_some_and(|draft| draft.graph_focus.is_focused(window))
            && self.cancel_machine_automation_drag()
        {
            cx.notify();
            return true;
        }
        false
    }

    fn press_envelope(
        &mut self,
        scope: &Scope,
        plot: Plot,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.machine_scope_current(scope, window, cx)
            || self.has_draft(cx)
            || !window.is_window_active()
        {
            return;
        }
        let Some(draft) = self.envelope_draft() else {
            return;
        };
        if !draft.parameter.enabled || draft.drag.is_some() || !valid_graph(&draft.parameter) {
            return;
        }
        let mut points = ensure_points(&draft.parameter, draft.parameter.points.clone());
        let hit = plot.hit(&draft.parameter, &points, event.position);
        if event.button == MouseButton::Right && event.modifiers == Modifiers::default() {
            if let Some(index) = hit.filter(|index| *index > 0 && *index + 1 < points.len()) {
                points.remove(index);
                cx.emit(Request::Machine(
                    scope.clone(),
                    Action::Commit(draft.replace_points(points)),
                ));
                cx.stop_propagation();
            }
            return;
        }
        if event.button != MouseButton::Left
            || (event.modifiers != Modifiers::default()
                && event.modifiers
                    != (Modifiers {
                        alt: true,
                        ..Default::default()
                    }))
            || (hit.is_none() && !plot.area.contains(&event.position))
        {
            return;
        }
        let index = hit.unwrap_or_else(|| {
            let value = plot.point(&draft.parameter, event.position);
            let curve = event.modifiers.alt.then(|| draft.curve(cx));
            insert_point(&mut points, value, curve.as_ref(), &draft.parameter)
        });
        let parameter = draft.parameter.id.clone();
        let focus = draft.graph_focus.clone();
        window.focus(&focus, cx);
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() && editor.cancel_machine_automation_drag() {
                cx.notify();
            }
        });
        let blur = cx.on_blur(&focus, window, |editor, _, cx| {
            if editor.cancel_machine_automation_drag() {
                cx.notify();
            }
        });
        let Some(draft) = self.envelope_draft_mut() else {
            return;
        };
        draft.drag = Some(Drag {
            scope: scope.clone(),
            parameter,
            owner: Rc::new(()),
            plot,
            press: event.position,
            point: index,
            inserted: hit.is_none(),
            original_point: points[index],
            preview: points,
            _activation: activation,
            _blur: blur,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn update_envelope(
        &mut self,
        plot: Option<Plot>,
        position: Point<Pixels>,
        released: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.envelope_draft_mut() else {
            return;
        };
        let Some(mut drag) = draft.drag.take() else {
            return;
        };
        cx.notify();
        if plot != Some(drag.plot)
            || !window.is_window_active()
            || !self.machine_scope_current(&drag.scope, window, cx)
            || self.has_draft(cx)
        {
            return;
        }
        let Some(draft) = self.envelope_draft_mut() else {
            return;
        };
        if draft.parameter.id != drag.parameter || !draft.graph_focus.is_focused(window) {
            return;
        }
        if position == drag.press {
            drag.preview[drag.point] = drag.original_point;
        } else {
            let value = drag.plot.point(&draft.parameter, position);
            move_point(&mut drag.preview, drag.point, value);
        }
        if released {
            cx.stop_propagation();
            if (drag.inserted || drag.preview[drag.point] != drag.original_point)
                && drag.preview != draft.parameter.points
            {
                let edit = draft.replace_points(drag.preview);
                cx.emit(Request::Machine(drag.scope, Action::Commit(edit)));
            }
        } else {
            draft.drag = Some(drag);
        }
    }

    pub(in crate::workbench::sound_object_editor::machine) fn machine_automation_graph(
        &self,
        draft: &Draft,
        scope: &Option<Scope>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let measure = cx.weak_entity();
        let view = measure.clone();
        let scope = scope.clone();
        div()
            .id("machine-automation-graph")
            .debug_selector(|| "machine-automation-graph".into())
            .role(Role::Group)
            .aria_label("Machine automation envelope")
            .track_focus(&draft.graph_focus)
            .min_h(unit(72.))
            .flex_1()
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let plot = Plot::new(bounds, window);
                        if let Some(editor) = measure.upgrade()
                            && let Some(drag) = editor
                                .read(cx)
                                .envelope_draft()
                                .and_then(|draft| draft.drag.as_ref())
                            && plot != Some(drag.plot)
                        {
                            let owner = drag.owner.clone();
                            let editor = editor.downgrade();
                            cx.defer(move |cx| {
                                _ = editor.update(cx, |editor, cx| {
                                    if editor
                                        .envelope_draft()
                                        .and_then(|draft| draft.drag.as_ref())
                                        .is_some_and(|drag| Rc::ptr_eq(&drag.owner, &owner))
                                        && editor.cancel_machine_automation_drag()
                                    {
                                        cx.notify();
                                    }
                                });
                            });
                        }
                        let hit = window.insert_hitbox(
                            bounds.intersect(&window.content_mask().bounds),
                            HitboxBehavior::Normal,
                        );
                        (plot, hit)
                    },
                    move |bounds, (plot, hit), window, cx| {
                        let Some(editor) = view.upgrade() else { return };
                        let Some(draft) = editor.read(cx).envelope_draft() else {
                            return;
                        };
                        window.paint_quad(fill(bounds, rgb(palette::CANVAS)));
                        if let Some(plot) = plot {
                            let others =
                                (editor.read(cx).machine.as_ref()).map_or_else(Vec::new, |state| {
                                    background(&state.binding.sound.parameters, &draft.parameter.id)
                                });
                            paint(plot, draft, &others, window, cx);
                            if let Some(scope) = scope.clone() {
                                let weak = view.clone();
                                window.on_mouse_event(
                                    move |event: &MouseDownEvent, phase, window, cx| {
                                        if phase == DispatchPhase::Bubble && hit.is_hovered(window)
                                        {
                                            _ = weak.update(cx, |editor, cx| {
                                                editor.press_envelope(
                                                    &scope, plot, event, window, cx,
                                                );
                                            });
                                        }
                                    },
                                );
                            }
                        }
                        watch_pointer(view.clone(), plot, window);
                    },
                )
                .size_full(),
            )
    }
}

fn valid_graph(parameter: &MachineParameter) -> bool {
    parameter.min.is_finite()
        && parameter.max.is_finite()
        && parameter.min <= parameter.max
        && parameter.points.iter().all(|point| {
            (0. ..=1.).contains(&point.x) && (parameter.min..=parameter.max).contains(&point.y)
        })
        && parameter
            .points
            .windows(2)
            .all(|pair| pair[0].x <= pair[1].x)
}

fn watch_pointer(editor: WeakEntity<SoundObjectEditor>, plot: Option<Plot>, window: &mut Window) {
    let mouse_move = editor.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && let Some(editor) = dragging(&mouse_move, cx)
        {
            editor.update(cx, |editor, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    editor.update_envelope(plot, event.position, false, window, cx);
                } else if editor.cancel_machine_automation_drag() {
                    cx.notify();
                }
            });
        }
    });
    let mouse_up = editor.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && let Some(editor) = dragging(&mouse_up, cx)
        {
            editor.update(cx, |editor, cx| {
                editor.update_envelope(plot, event.position, true, window, cx)
            });
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture
            && let Some(editor) = dragging(&editor, cx)
        {
            editor.update(cx, |editor, cx| {
                if editor.cancel_machine_automation_drag() {
                    cx.notify();
                }
            });
        }
    });
}

fn dragging(editor: &WeakEntity<SoundObjectEditor>, cx: &App) -> Option<Entity<SoundObjectEditor>> {
    editor.upgrade().filter(|editor| {
        editor
            .read(cx)
            .envelope_draft()
            .is_some_and(|draft| draft.drag.is_some())
    })
}

/// The other enabled lines in Electron's drawing order, each with the color of
/// its place among the enabled parameters sorted by name.
fn background<'a>(
    parameters: &'a [MachineParameter],
    selected: &str,
) -> Vec<(&'a MachineParameter, u32)> {
    let mut enabled: Vec<_> = parameters.iter().filter(|p| p.enabled).collect();
    enabled.sort_by_cached_key(|p| (parameter_name(p).to_lowercase(), parameter_name(p)));
    enabled
        .into_iter()
        .zip(palette::MACHINE_LINES.iter().cycle())
        .filter(|(parameter, _)| parameter.id != selected && valid_graph(parameter))
        .map(|(parameter, &color)| (parameter, darken(color)))
        .collect()
}

fn darken(color: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |dark, shift| {
        dark | ((color >> shift & 0xff) * 7 / 10) << shift
    })
}

fn stroke(
    plot: Plot,
    parameter: &MachineParameter,
    points: &[ScoreLinePoint],
    curve: &AutomationCurve,
    width: f32,
    color: u32,
    window: &mut Window,
) {
    let Some(first) = points.first() else { return };
    let mut line = PathBuilder::stroke(unit(width).to_pixels(plot.rem));
    line.move_to(plot.position(parameter, first));
    for pair in points.windows(2) {
        for sample in segment(&pair[0], &pair[1], curve) {
            line.line_to(plot.position(parameter, &sample));
        }
    }
    if let Ok(path) = line.build() {
        window.paint_path(path, rgb(color));
    }
}

// The lines last stroked behind the selected one.
#[cfg(test)]
std::thread_local! {
    static PAINTED: std::cell::RefCell<Vec<String>> = Default::default();
}

fn paint(
    plot: Plot,
    draft: &Draft,
    others: &[(&MachineParameter, u32)],
    window: &mut Window,
    cx: &App,
) {
    if !valid_graph(&draft.parameter) {
        return;
    }
    let bounds = plot.area;
    window.paint_quad(
        fill(bounds, rgb(palette::CANVAS))
            .border_widths(px(1.))
            .border_color(rgb(palette::MUTED)),
    );
    #[cfg(test)]
    PAINTED.with_borrow_mut(Vec::clear);
    for &(parameter, color) in others {
        #[cfg(test)]
        PAINTED.with_borrow_mut(|lines| lines.push(parameter.id.clone()));
        let curve = AutomationCurve::from_snapshot(&parameter.curve, &parameter.resolution);
        stroke(
            plot,
            parameter,
            &parameter.points,
            &curve,
            1.8,
            color,
            window,
        );
    }
    let curve = draft.curve(cx);
    let graph;
    let points = if let Some(drag) = draft.drag.as_ref().filter(|drag| drag.plot == plot) {
        drag.preview.as_slice()
    } else {
        graph = draft.graph_points(cx);
        graph.as_ref()
    };
    if points.is_empty() {
        return;
    }
    let position = |value: &ScoreLinePoint| plot.position(&draft.parameter, value);
    let color = if draft.enabled {
        palette::MACHINE_ENVELOPE
    } else {
        palette::MUTED
    };
    stroke(plot, &draft.parameter, points, &curve, 2.2, color, window);
    let color = rgb(color);
    let radius = unit(3.).to_pixels(plot.rem);
    for sample in points {
        window.paint_quad(
            fill(
                Bounds::new(
                    position(sample) - point(radius, radius),
                    size(radius * 2., radius * 2.),
                ),
                rgb(palette::CANVAS),
            )
            .corner_radii(radius)
            .border_widths(px(1.))
            .border_color(color),
        );
    }
}
