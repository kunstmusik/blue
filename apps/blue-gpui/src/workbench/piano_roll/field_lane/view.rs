//! The field lane shares the note grid's measured time axis and selection.
use super::*;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::{
    Icon, IconName,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll) fn field_lane_view(
        &self,
        binding: &Rc<PianoRollBinding>,
        height: f32,
        cx: &Context<Self>,
    ) -> Div {
        let pressed = binding.clone();
        let field = self.field_lane.field.unwrap_or(0);
        let selected = binding
            .roll
            .field_definitions
            .get(field)
            .map_or("", |field| field.field_name.as_str());
        let selector_binding = binding.clone();
        let view = cx.weak_entity();
        let select = Button::new("piano-roll-field-selector")
            .ghost()
            .compact()
            .h(unit(height - 2.))
            .w(unit(geometry::PITCH_WIDTH - 2.))
            .px(unit(4.))
            .py_0()
            .min_w_0()
            .cursor_pointer()
            .accessibility_label("Piano roll field")
            .text_color(rgb(palette::MUTED))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .child(crate::style::control_text(selected.to_owned()).truncate())
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(14.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            )
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                selector_binding
                    .roll
                    .field_definitions
                    .iter()
                    .enumerate()
                    .fold(menu, |menu, (index, definition)| {
                        let editor = view.clone();
                        let binding = selector_binding.clone();
                        let selector = format!("piano-roll-lane-field-{index}");
                        let name: SharedString = definition.field_name.clone().into();
                        let label = name.clone();
                        menu.item(
                            PopupMenuItem::element(move |_, _| {
                                let selector = selector.clone();
                                crate::style::popup::label(name.clone())
                                    .debug_selector(move || selector.clone())
                            })
                            .accessibility_label(label)
                            .checked(index == field)
                            .on_click(move |_, window, cx| {
                                let _ = editor.update(cx, |editor, cx| {
                                    if editor.tab == RollTab::Notes
                                        && window.is_window_active()
                                        && editor.dock.geometry(cx).is_some()
                                        && editor.current_binding(&binding, cx)
                                    {
                                        editor.cancel(cx);
                                        editor.field_lane.field = Some(index);
                                        cx.notify();
                                    }
                                });
                            }),
                        )
                    })
            });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .id("piano-roll-field-splitter")
                    .debug_selector(|| "piano-roll-field-splitter".into())
                    .role(Role::Splitter)
                    .aria_label("Resize piano roll grid and field editor")
                    .aria_value(format!("{height:.0} pixels"))
                    .track_focus(&self.field_lane.split_focus)
                    .tab_index(0)
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(unit(SPLITTER))
                    .cursor(CursorStyle::ResizeUpDown)
                    .bg(rgb(palette::SIDEBAR))
                    .hover(|style| style.bg(rgb(palette::BUTTON)))
                    .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::start_lane_resize))
                    .on_key_down(cx.listener(|editor, event: &KeyDownEvent, window, cx| {
                        let step =
                            crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                        // Field lane is the second (bottom) pane: Up grows it, Down shrinks it.
                        let delta = match event.keystroke.key.as_str() {
                            "up" => step,
                            "down" => -step,
                            "home" => f32::INFINITY,
                            "end" => f32::NEG_INFINITY,
                            _ => return,
                        };
                        cx.stop_propagation();
                        editor.step_lane_split(delta, window, cx);
                    }))
                    .child(div().w(unit(40.)).h(px(1.)).bg(rgba(palette::DIVIDER))),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(unit(height))
                    .child(
                        div()
                            .debug_selector(|| "piano-roll-field-selector".into())
                            .w(unit(geometry::PITCH_WIDTH))
                            .flex_none()
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgba(palette::FAINT_DIVIDER))
                            .bg(rgb(palette::SIDEBAR))
                            .child(select),
                    )
                    .child(
                        div()
                            .id("piano-roll-field-lane")
                            .debug_selector(|| "piano-roll-field-lane".into())
                            .role(Role::Group)
                            .aria_label("Piano roll field values")
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .bg(rgb(palette::CANVAS))
                            .on_scroll(cx.listener(Self::scroll_wheel))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |editor, event, window, cx| {
                                    editor.press_field_pin(pressed.clone(), event, window, cx);
                                }),
                            )
                            .child(self.field_lane_canvas(cx))
                            .children(self.field_lane_readout(binding, cx)),
                    ),
            )
    }

    fn field_lane_canvas(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let measure = cx.weak_entity();
        let draw = measure.clone();
        let measured = self.field_lane.measured.clone();
        canvas(
            move |bounds, window, cx| {
                let lane = LaneFrame {
                    bounds,
                    visible: bounds.intersect(&window.content_mask().bounds),
                };
                if measured.replace(Some(lane)) != Some(lane) {
                    let measure = measure.clone();
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |editor, cx| {
                            if editor
                                .captured_geometry()
                                .and_then(|geometry| geometry.lane)
                                .is_some_and(|captured| !editor.field_lane.measured_is(captured))
                            {
                                editor.cancel(cx);
                            }
                        });
                    });
                }
                (
                    lane,
                    window.insert_hitbox(lane.visible, HitboxBehavior::Normal),
                )
            },
            move |_, (lane, hitbox), window, cx| {
                let Some(draw) = draw.upgrade() else { return };
                let editor = draw.read(cx);
                let Some((space, binding)) =
                    editor.scroll.measured.get().zip(editor.binding.as_ref())
                else {
                    return;
                };
                let Some(field) = editor.field_lane.field else {
                    return;
                };
                if binding.roll.field_definitions.get(field).is_none() {
                    return;
                }
                let drag = editor
                    .gesture
                    .as_ref()
                    .filter(|drag| Rc::ptr_eq(&drag.binding, binding));
                let preview = drag
                    .and_then(|drag| match &drag.preview {
                        Some(Preview::Field(values)) => Some(values.as_slice()),
                        _ => None,
                    })
                    .unwrap_or_default();
                if paint_lane(
                    lane,
                    space,
                    &binding.roll,
                    field,
                    editor.selected.as_ref(),
                    preview,
                    window,
                ) {
                    window.set_cursor_style(CursorStyle::ResizeUpDown, &hitbox);
                }
            },
        )
        .size_full()
    }

    fn field_lane_readout(&self, binding: &PianoRollBinding, cx: &App) -> Option<Div> {
        let drag = self.gesture.as_ref()?;
        if !std::ptr::eq(drag.binding.as_ref(), binding) {
            return None;
        }
        let GestureMode::Field(drag_field) = &drag.mode else {
            return None;
        };
        let field = binding.roll.field_definitions.get(drag_field.field)?;
        let lane = self.field_lane.measured.get()?;
        let current = match drag.preview.as_ref() {
            Some(Preview::Field(values)) => {
                values.iter().find(|p| p.index == drag_field.grabbed)?.value
            }
            _ => value(&binding.roll, drag_field.grabbed, drag_field.field)?,
        };
        let point = lane.pin(
            drag.geometry.space,
            &binding.roll,
            drag_field.grabbed,
            drag_field.field,
            current,
        )?;
        let shown = match field.field_type {
            PianoFieldType::Continuous => continuous_readout(current),
            PianoFieldType::Discrete => format!("{current:.0}"),
        };
        let top =
            (point.y - lane.bounds.top() - unit(14.).to_pixels(cx.theme().font_size)).max(px(0.));
        Some(
            div()
                .debug_selector(|| "piano-roll-field-readout".into())
                .absolute()
                .left(point.x - lane.bounds.left() + unit(8.).to_pixels(cx.theme().font_size))
                .top(top)
                .rounded(unit(4.))
                .px(unit(5.))
                .bg(rgb(palette::POPOVER))
                .blue_text(TextRole::Callout)
                .text_color(rgb(palette::EMPHASIS))
                .child(format!("{}: {shown}", field.field_name)),
        )
    }
}

fn paint_lane(
    lane: LaneFrame,
    space: Space,
    roll: &PianoRollProjection,
    field: usize,
    selection: &NoteSelection,
    preview: &[PianoFieldValue],
    window: &mut Window,
) -> bool {
    let definition = &roll.field_definitions[field];
    let rem = space.rem;
    let line = unit(1.).to_pixels(rem);
    let lane_height = lane.bounds.size.height;
    let bottom = lane.bounds.bottom() - unit(5.).to_pixels(rem);
    let radius = unit(3.).to_pixels(rem);
    let hit_radius = unit(8.).to_pixels(rem);
    let mouse = window.mouse_position();
    let mut hovered = false;
    window.with_content_mask(
        Some(ContentMask {
            bounds: lane.visible,
        }),
        |window| {
            if let Some(step) = space.domain.snap {
                let stride = (4. / (step * space.beat_px)).ceil().max(1.);
                for beat in drawing::visible_beats(space, step * stride) {
                    let x = lane.bounds.left() + px(space.x(beat) as f32) + radius;
                    let bar = (beat - (beat / 4.).round() * 4.).abs() < 0.001;
                    window.paint_quad(fill(
                        Bounds::new(point(x, lane.bounds.top()), size(line, lane_height)),
                        white().opacity(if bar { 0.09 } else { 0.04 }),
                    ));
                }
            }
            if definition.max_value > definition.min_value {
                let mut cells = 4;
                for _ in 0..6 {
                    if lane.usable(rem) / unit(12. * (cells * 2) as f32).to_pixels(rem) < 1. {
                        break;
                    }
                    cells *= 2;
                }
                for row in 0..=cells {
                    let y = lane.y(row as f64 / cells as f64, rem);
                    let major = row % (cells / 4) == 0;
                    window.paint_quad(fill(
                        Bounds::new(
                            point(lane.bounds.left(), y),
                            size(lane.bounds.size.width, line),
                        ),
                        white().opacity(if major { 0.09 } else { 0.04 }),
                    ));
                }
            }
            for index in 0..roll.notes.len() {
                let current = preview
                    .binary_search_by_key(&index, |v| v.index)
                    .ok()
                    .map(|i| preview[i].value)
                    .or_else(|| value(roll, index, field));
                let Some(pin) =
                    current.and_then(|value| lane.pin(space, roll, index, field, value))
                else {
                    continue;
                };
                let selected = selection.members.contains(&index);
                hovered |= (pin - mouse).magnitude() < pixels(hit_radius);
                let stem = rgb(if selected {
                    palette::EMPHASIS
                } else {
                    palette::MUTED
                })
                .opacity(0.45);
                if bottom > pin.y {
                    window.paint_quad(fill(Bounds::new(pin, size(line, bottom - pin.y)), stem));
                }
                let color = rgb(if selected {
                    palette::BRIGHT
                } else {
                    palette::CANVAS
                });
                let edge = rgb(if selected {
                    palette::BRIGHT
                } else {
                    palette::MUTED
                });
                window.paint_quad(quad(
                    Bounds::new(pin - point(radius, radius), size(radius * 2., radius * 2.)),
                    radius,
                    color,
                    line,
                    edge,
                    BorderStyle::Solid,
                ));
            }
        },
    );
    hovered
}

fn continuous_readout(value: f64) -> String {
    if value == 0. {
        return "0.00".into();
    }
    let scientific = format!("{value:.2e}");
    let exponent = scientific
        .rsplit_once('e')
        .and_then(|(_, exp)| exp.parse::<i32>().ok());
    if let Some(exp @ -6..=2) = exponent {
        let digits = (2 - exp) as usize;
        format!("{value:.digits$}")
    } else {
        scientific
    }
}

#[cfg(test)]
mod tests {
    use super::continuous_readout;

    #[test]
    fn field_readout_preserves_significant_digits_for_small_values() {
        assert_eq!(continuous_readout(0.000_012_345), "0.0000123");
        assert_eq!(continuous_readout(0.000_000_012_345), "1.23e-8");
        assert_eq!(continuous_readout(0.90001), "0.900");
        assert_eq!(continuous_readout(-0.), "0.00");
    }
}
