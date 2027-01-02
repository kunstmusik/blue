mod envelope;

use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{AutomationCurve, MachineParameter, ScoreLinePoint};
use gpui_kit::component::{
    Disableable,
    checkbox::Checkbox,
    input::{Input, Textarea},
    menu::DropdownMenu,
};

pub(super) struct Draft {
    pub(super) parameter: MachineParameter,
    enabled: bool,
    graph_focus: FocusHandle,
    drag: Option<envelope::Drag>,
    curve: String,
    resolution: Entity<InputState>,
    points: Entity<TextareaState>,
    clean_points: String,
    _resolution_changed: Subscription,
    _points_changed: Subscription,
}

impl Draft {
    pub(super) fn new(
        parameter: &MachineParameter,
        window: &mut Window,
        cx: &mut Context<SoundObjectEditor>,
    ) -> Self {
        let text = parameter
            .points
            .iter()
            .map(|point| format!("{}, {}", point.x, point.y))
            .collect::<Vec<_>>()
            .join("\n");
        let resolution =
            cx.new(|cx| InputState::new(window, cx).default_value(parameter.resolution.clone()));
        let points = cx.new(|cx| TextareaState::new(window, cx).rows(5).default_value(text));
        let clean_points = points.read(cx).text().to_string();
        let resolution_changed = crate::workbench::listeners::listen(
            cx,
            &resolution,
            window,
            |editor, input, event: &InputEvent, window, cx| {
                if editor
                    .machine
                    .as_ref()
                    .and_then(|state| state.automation.as_ref())
                    .is_some_and(|draft| draft.resolution == *input)
                {
                    editor.automation_input(event, window, cx);
                }
            },
        );
        let points_changed = crate::workbench::listeners::listen(
            cx,
            &points,
            window,
            |editor, input, event: &InputEvent, window, cx| {
                if editor
                    .machine
                    .as_ref()
                    .and_then(|state| state.automation.as_ref())
                    .is_some_and(|draft| draft.points == *input)
                {
                    editor.automation_input(event, window, cx);
                }
            },
        );
        Self {
            enabled: parameter.enabled,
            graph_focus: cx.focus_handle().tab_stop(true),
            drag: None,
            curve: parameter.curve.clone(),
            parameter: parameter.clone(),
            resolution,
            points,
            clean_points,
            _resolution_changed: resolution_changed,
            _points_changed: points_changed,
        }
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub(super) fn changed(&self, cx: &App) -> bool {
        let resolution = self.resolution.read(cx);
        let points = self.points.read(cx);
        self.enabled != self.parameter.enabled
            || self.curve != self.parameter.curve
            || resolution.is_composing()
            || points.is_composing()
            || resolution.value().as_ref() != self.parameter.resolution
            || points.text() != self.clean_points.as_str()
    }

    pub(super) fn focused(&self, window: &Window, cx: &App) -> bool {
        (self.resolution.focus_handle(cx).is_focused(window)
            && !self.resolution.read(cx).is_composing())
            || (self.points.focus_handle(cx).is_focused(window)
                && !self.points.read(cx).is_composing())
    }

    pub(super) fn edit(&self, cx: &App) -> Result<MachineEdit, String> {
        let resolution = self.resolution.read(cx);
        let points = self.points.read(cx);
        if resolution.is_composing() || points.is_composing() {
            return Err("Finish composing the private automation first.".into());
        }
        let points = if points.text() == self.clean_points.as_str() {
            self.parameter.points.clone()
        } else {
            parse(&points.text().to_string())?
        };
        Ok(MachineEdit::SetAutomation {
            parameter: self.parameter.id.clone(),
            enabled: self.enabled,
            curve: self.curve.clone(),
            resolution: resolution.value().trim().into(),
            points,
        })
    }
}

fn parse(text: &str) -> Result<Vec<ScoreLinePoint>, String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let parse_number = |value: &str| {
                value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
            };
            let point = line.split_once(',').and_then(|(x, y)| {
                Some(ScoreLinePoint {
                    x: parse_number(x)?,
                    y: parse_number(y)?,
                })
            });
            point.ok_or_else(|| {
                "Enter one normalized position and value per line, separated by a comma.".into()
            })
        })
        .collect()
}

impl SoundObjectEditor {
    fn automation_input(
        &mut self,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.idle_edit.take();
            }
            InputEvent::Blur => self.schedule_edit(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Where playback is within the open automation graph's placement.
    pub(in crate::workbench::sound_object_editor) fn machine_cursor(
        &self,
        cx: &App,
    ) -> Option<f64> {
        let state = self.machine.as_ref()?;
        (state.tab == Tab::Automation)
            .then(|| (self.machine_surface.read(cx)).machine_cursor(&state.binding.target, cx))?
    }

    pub(super) fn machine_automation(
        &self,
        state: &State,
        scope: &Option<Scope>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(draft) = &state.automation else {
            return div()
                .p(unit(10.))
                .text_color(rgb(palette::MUTED))
                .child("No private automation parameters.")
                .into_any_element();
        };
        let current = scope.is_some();
        let changed = state.changed(cx);
        let selected = draft.parameter.id.clone();
        let binding = state.binding.clone();
        let owner = cx.weak_entity();
        let select_scope = scope.clone();
        let select = view::button(
            "machine-automation-parameter",
            parameter_name(&draft.parameter),
        )
        .accessibility_label("Private automation parameter")
        .disabled(!current || changed)
        .dropdown_menu(move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            binding
                .sound
                .parameters
                .iter()
                .fold(menu, |menu, parameter| {
                    let owner = owner.clone();
                    let scope = select_scope.clone();
                    let chosen = parameter.id.clone();
                    menu.item(
                        crate::style::popup::item(parameter_name(parameter))
                            .checked(chosen == selected)
                            .on_click(move |_, window, cx| {
                                if let Some(scope) = &scope {
                                    _ = owner.update(cx, |editor, cx| {
                                        if editor.machine_scope_current(scope, window, cx)
                                            && !editor.machine_dirty(cx)
                                            && let Some(state) = &mut editor.machine
                                            && let Some(parameter) = state
                                                .binding
                                                .sound
                                                .parameters
                                                .iter()
                                                .find(|p| p.id == chosen)
                                        {
                                            state.automation =
                                                Some(Draft::new(parameter, window, cx));
                                            editor.presentation += 1;
                                            cx.notify();
                                        }
                                    });
                                }
                            }),
                    )
                })
        });
        let enable_scope = scope.clone();
        let enabled = Checkbox::new("machine-automation-enabled")
            .debug_selector(|| "machine-automation-enabled".into())
            .blue_label("Enabled")
            .checked(draft.enabled)
            .disabled(!current)
            .on_click(cx.listener(move |editor, enabled: &bool, window, cx| {
                if let Some(scope) = &enable_scope
                    && editor.machine_scope_current(scope, window, cx)
                    && let Some(draft) = editor
                        .machine
                        .as_mut()
                        .and_then(|state| state.automation.as_mut())
                {
                    draft.enabled = *enabled;
                    editor.schedule_edit(window, cx);
                    cx.notify();
                }
            }));
        let curve_scope = scope.clone();
        let owner = cx.weak_entity();
        let active_curve = draft.curve.clone();
        let curve = view::button("machine-automation-curve", draft.curve.clone())
            .accessibility_label("Private automation curve")
            .disabled(!current)
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                ["LINEAR", "STEP", "EXPONENTIAL"]
                    .into_iter()
                    .fold(menu, |menu, curve| {
                        let owner = owner.clone();
                        let scope = curve_scope.clone();
                        menu.item(
                            crate::style::popup::item(curve)
                                .checked(curve == active_curve)
                                .on_click(move |_, window, cx| {
                                    if let Some(scope) = &scope {
                                        _ = owner.update(cx, |editor, cx| {
                                            if editor.machine_scope_current(scope, window, cx)
                                                && let Some(draft) = editor
                                                    .machine
                                                    .as_mut()
                                                    .and_then(|state| state.automation.as_mut())
                                            {
                                                draft.curve = curve.into();
                                                editor.schedule_edit(window, cx);
                                                cx.notify();
                                            }
                                        });
                                    }
                                }),
                        )
                    })
            });
        div()
            .id("machine-automation")
            .overflow_y_scroll()
            .flex_1()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .child(beat_ruler(self.project.read(cx).history().and_then(
                |history| {
                    history
                        .document()
                        .machine_timeline_range(&state.binding.target)
                },
            )))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(unit(96.))
                    .child(self.machine_automation_graph(draft, scope, cx))
                    .children(self.machine_cursor(cx).map(cursor)),
            )
            .child(
                view::toolbar()
                    .child("Automation")
                    .child(select)
                    .child(enabled)
                    .child(curve)
                    .child(div().child("Resolution"))
                    .child(
                        div()
                            .w(unit(78.))
                            .debug_selector(|| "machine-automation-resolution".into())
                            .child(
                                Input::new(&draft.resolution)
                                    .readonly(!current)
                                    .h(unit(23.))
                                    .blue_text(TextRole::Body),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px(unit(8.))
                    .pb(unit(8.))
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .child("Points (position, value)")
                    .child(
                        div()
                            .debug_selector(|| "machine-automation-points".into())
                            .child(
                                Textarea::new(&draft.points)
                                    .readonly(!current)
                                    .aria_label("Machine automation points")
                                    .blue_text(TextRole::Body),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// Inset like the plot so that the line meets the envelope at the same phase.
fn cursor(phase: f64) -> Div {
    div()
        .absolute()
        .top(unit(6.))
        .bottom(unit(6.))
        .left(unit(6.))
        .right(unit(6.))
        .child(
            div()
                .debug_selector(|| "machine-automation-cursor".into())
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(phase as f32))
                .w(px(1.))
                .bg(rgb(palette::MACHINE_CURSOR)),
        )
}

// Show the score range where a single clock exists. Nested or repeated
// placements fall back to their local normalized envelope coordinates.
fn beat_ruler(range: Option<(f64, f64)>) -> Div {
    let (start, end) = range.unwrap_or((0., 1.));
    div()
        .flex_none()
        .h(unit(24.))
        .flex()
        .items_end()
        .justify_between()
        .overflow_hidden()
        .bg(rgb(palette::PANEL_HEADER))
        .border_b_1()
        .border_color(rgb(palette::BORDER))
        .blue_text(TextRole::Subheadline)
        .text_color(rgb(palette::MUTED))
        .children((0..=6).map(|index| {
            let beat = start + (end - start) * f64::from(index) / 6.;
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(format!("{beat:.2}"))
        }))
}

fn parameter_name(parameter: &MachineParameter) -> String {
    if parameter.name.is_empty() {
        parameter.id.clone()
    } else {
        parameter.name.clone()
    }
}

fn segment<'a>(
    from: &ScoreLinePoint,
    to: &ScoreLinePoint,
    curve: &'a AutomationCurve,
) -> impl Iterator<Item = ScoreLinePoint> + 'a {
    let start = (from.x, from.y);
    let end = (to.x, to.y);
    let span = to.x - from.x;
    let samples = if span <= 0. || !span.is_finite() {
        0
    } else if curve.requires_sampling() && !curve.is_step() {
        33
    } else {
        2
    };
    (0..samples)
        .map(move |index| {
            let x = if index + 1 == samples {
                end.0
            } else {
                start.0 + span * f64::from(index) / f64::from(samples - 1)
            };
            ScoreLinePoint {
                x,
                y: curve.between(start, end, x),
            }
        })
        .filter(|point| point.x.is_finite() && point.y.is_finite())
        .chain(std::iter::once(*to))
}

#[cfg(test)]
mod tests {
    use super::{AutomationCurve, ScoreLinePoint, segment};

    #[test]
    fn exponential_plot_uses_geometric_interpolation_and_exact_handles() {
        let curve = AutomationCurve::from_snapshot("EXPONENTIAL", "-1");
        let from = ScoreLinePoint { x: 0., y: 0.01 };
        let to = ScoreLinePoint { x: 1., y: 1. };
        let points: Vec<_> = segment(&from, &to, &curve).collect();
        let middle = points.iter().find(|p| p.x == 0.5).unwrap();
        assert!((middle.y - 0.1).abs() < 1e-12);
        assert_eq!(points.last(), Some(&to));
        let vertical = ScoreLinePoint { x: 0., y: 1. };
        assert_eq!(
            segment(&from, &vertical, &curve).collect::<Vec<_>>(),
            [vertical]
        );
    }
}
