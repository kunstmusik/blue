use super::*;
use crate::style::{BlueTypography, TextRole};
use crate::workbench::bsb::{layout::Rect, paint};
use blue_data::project::{BsbGrid, BsbGridStyle};
use gpui_kit::component::{menu::ContextMenuExt, scroll::ScrollableElement};

impl BsbSurface {
    pub(in crate::workbench::bsb) fn design_canvas(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(interface) = &self.interface else {
            return div().into_any_element();
        };
        let Some(layout) = self.designer.layout.clone() else {
            return div().into_any_element();
        };
        let grid = interface.grid;
        let d = &self.designer;
        let measured = d.viewport.clone();
        let resized = cx.weak_entity();
        let (available, height) = measured.get().map(Frame::logical_size).unwrap_or_default();
        let max_sheet = (available - 212.).max(180.);
        let width = d
            .drag
            .as_ref()
            .and_then(|p| p.width)
            .or(d.sheet_width)
            .unwrap_or(250.)
            .clamp(180., max_sheet);
        let canvas_width = available - 12. - width;
        let canvas_height = height - if d.path.is_empty() { 0. } else { 29. };
        let view = cx.weak_entity();
        let menu = view.clone();
        let frame = self.frame.clone();
        let owner = self.binding.clone();
        let path = d.path.clone();
        let scroll_id = SharedString::from(format!(
            "bsb-designer-{:?}-{:?}",
            owner.as_ref().map(|b| &b.target),
            path.last()
        ));
        let pointer = Rc::new(Cell::new(None));
        let press = pointer.clone();
        let preview = d
            .drag
            .as_ref()
            .and_then(|p| p.preview.clone())
            .unwrap_or_else(|| layout.clone());
        // Keep the dimensions that were scrollable at press, and expand for
        // transient content beyond them. Release or cancellation retires this extent.
        let content_width = layout.width.max(preview.width).max(600.).max(canvas_width);
        let content_height = layout
            .height
            .max(preview.height)
            .max(400.)
            .max(canvas_height);
        let selection = d.selection.clone();
        let marquee = d.drag.as_ref().and_then(|p| p.marquee);
        let count = selection.len();
        let selected = d.selected().map(|i| &i.widget);
        let content = div()
            .id("bsb-design-canvas")
            .debug_selector(|| "bsb-design-canvas".into())
            .track_focus(&self.focus)
            .relative()
            .flex_none()
            .w(unit(content_width))
            .h(unit(content_height))
            .min_w_full()
            .min_h_full()
            .on_mouse_down(MouseButton::Left, self.press_handler(cx))
            .on_key_down(cx.listener(Self::design_key))
            .on_action(
                cx.listener(|s, _: &gpui_kit::component::input::Paste, w, cx| {
                    if !s.clipboard_action("v", w, cx) {
                        cx.propagate();
                    }
                }),
            )
            .on_action(
                cx.listener(|s, _: &gpui_kit::component::input::Copy, w, cx| {
                    if !s.clipboard_action("c", w, cx) {
                        cx.propagate();
                    }
                }),
            )
            .on_action(
                cx.listener(|s, _: &gpui_kit::component::input::Cut, w, cx| {
                    if !s.clipboard_action("x", w, cx) {
                        cx.propagate();
                    }
                }),
            )
            .child(
                gpui_kit::canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let space = Frame::new(bounds, window, cx);
                        let clip = window.content_mask().bounds;
                        // Kit defers the menu builder. A keyboard invocation has no
                        // pointer target and must act on the current selection.
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, w, _| {
                            if phase == DispatchPhase::Capture
                                && event.button == MouseButton::Right
                                && bounds.contains(&event.position)
                                && clip.contains(&event.position)
                            {
                                press.set(Some((space, event.position)));
                                let pending = press.clone();
                                w.on_next_frame(move |_, _| pending.set(None));
                            }
                        });
                        if frame.replace(Some(space)) != Some(space) {
                            let pending = view.clone();
                            cx.defer(move |cx| {
                                let _ = pending.update(cx, |s, cx| {
                                    if s.designer
                                        .drag
                                        .as_ref()
                                        .is_some_and(|p| p.canvas_changed(s.frame.get()))
                                    {
                                        s.cancel(cx);
                                    }
                                });
                            });
                        }
                        let zoom = scale(window.rem_size());
                        draw_grid(grid, bounds, zoom, window);
                        paint::paint(
                            &preview,
                            bounds.origin,
                            zoom,
                            paint::Overlay::default(),
                            window,
                            cx,
                        );
                        draw_selection(&preview, &selection, bounds.origin, zoom, window);
                        if let Some(r) = marquee {
                            let a = Bounds::new(
                                bounds.origin + point(px(r.x * zoom), px(r.y * zoom)),
                                size(px(r.w * zoom), px(r.h * zoom)),
                            );
                            window.paint_quad(quad(
                                a,
                                px(0.),
                                rgba(crate::style::palette::BSB_MARQUEE),
                                px(zoom),
                                rgb(palette::FOCUS),
                                BorderStyle::Solid,
                            ));
                        }
                        Self::capture(view, window);
                    },
                )
                .size_full(),
            )
            .context_menu(move |items, window, cx| {
                let Some(entity) = menu.upgrade() else {
                    return items;
                };
                let Some(design) = entity.update(cx, |s, cx| {
                    if s.binding != owner || s.designer.path != path {
                        return None;
                    }
                    s.design_menu(pointer.take(), window, cx)
                }) else {
                    return items;
                };
                design.render(items, window, cx)
            });
        let mut left = div().flex_1().min_w(unit(200.)).min_h_0().flex().flex_col();
        if !d.path.is_empty() {
            let mut bar = div()
                .flex()
                .items_center()
                .flex_none()
                .overflow_hidden()
                .h(unit(29.))
                .px(unit(8.))
                .gap(unit(4.))
                .bg(rgb(palette::SIDEBAR))
                .border_b_1()
                .border_color(rgb(palette::BORDER))
                .blue_text(TextRole::Callout)
                .child(self.crumb(0, "Root", cx));
            let mut list = &interface.widgets[..];
            for (depth, id) in d.path.iter().enumerate() {
                let Some((title, children)) = group(list, id) else {
                    break;
                };
                bar = bar
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(unit(12.))
                            .text_color(rgb(palette::MUTED)),
                    )
                    .child(self.crumb(depth + 1, title, cx));
                list = children;
            }
            left = left.child(bar);
        }
        let divider = div()
            .id("bsb-sheet-divider")
            .debug_selector(|| "bsb-sheet-divider".into())
            .role(Role::Splitter)
            .aria_label("BSB Interface and Properties")
            .aria_value(format!("{width:.0} pixels"))
            .track_focus(&d.sheet_focus)
            .tab_index(0)
            .w(unit(12.))
            .h_full()
            .flex_none()
            .bg(rgb(palette::SIDEBAR))
            .cursor_ew_resize()
            .flex()
            .items_center()
            .justify_center()
            .child(div().bg(rgba(palette::DIVIDER)).w(px(1.)).h(unit(40.)))
            .hover(|s| s.bg(rgb(palette::BUTTON)))
            .focus_visible(|s| s.bg(rgb(palette::BUTTON_HOVER)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, event: &MouseDownEvent, window, cx| {
                    let (Some(frame), Some(binding)) = (s.frame.get(), s.binding.clone()) else {
                        return;
                    };
                    if !s.current(&binding, window, cx) || s.settle_field_press(window, cx) {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    window.focus(&s.designer.sheet_focus, cx);
                    if event.click_count == 2 {
                        s.designer.sheet_width = None;
                        crate::window_layout::save_split(
                            crate::window_layout::SplitKey::BsbInterfaceProperties,
                            None,
                            cx,
                        );
                        cx.notify();
                        return;
                    }
                    let Some(outer) = s
                        .designer
                        .viewport
                        .get()
                        .filter(|frame| frame.current(window, cx))
                    else {
                        return;
                    };
                    let width = width.min((outer.logical_size().0 - 212.).max(180.));
                    s.begin_design_drag(
                        frame,
                        binding,
                        frame.point(event.position),
                        Action::Split { width, outer },
                        window,
                        cx,
                    );
                }),
            )
            .on_key_down(cx.listener(|s, event: &KeyDownEvent, window, cx| {
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                // Properties sheet is the second (right) pane.
                let delta = match event.keystroke.key.as_str() {
                    "left" => step,
                    "right" => -step,
                    "home" => f32::INFINITY,
                    "end" => f32::NEG_INFINITY,
                    _ => return,
                };
                let Some(binding) = s.binding.clone() else {
                    return;
                };
                if !s.current(&binding, window, cx) {
                    return;
                }
                cx.stop_propagation();
                s.designer.cancel_drag();
                let Some(outer) = s
                    .designer
                    .viewport
                    .get()
                    .filter(|frame| frame.current(window, cx))
                else {
                    return;
                };
                let max = (outer.logical_size().0 - 212.).max(180.);
                let current = s.designer.sheet_width.unwrap_or(250.).clamp(180., max);
                let next = (current + delta).clamp(180., max);
                if next != current {
                    s.designer.sheet_width = Some(next);
                    crate::window_layout::save_split(
                        crate::window_layout::SplitKey::BsbInterfaceProperties,
                        Some(next),
                        cx,
                    );
                    cx.notify();
                }
            }));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .overflow_hidden()
            .child(
                gpui_kit::canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let outer = Frame::new(bounds, window, cx);
                        if measured.replace(Some(outer)) != Some(outer) {
                            cx.defer(move |cx| {
                                let _ = resized.update(cx, |surface, cx| {
                                    let designer = &mut surface.designer;
                                    if designer.drag.as_ref().is_some_and(|drag| {
                                        drag.outer_changed(designer.viewport.get())
                                    }) {
                                        designer.cancel_drag();
                                    }
                                    cx.notify();
                                });
                            });
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                left.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .child(content)
                        .overflow_scrollbar()
                        .id(scroll_id),
                ),
            )
            .child(divider)
            .child(
                div()
                    .w(unit(width))
                    .min_w(unit(180.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(sheet::render(self, selected, count, grid, cx)),
            )
            .into_any_element()
    }

    fn crumb(&self, depth: usize, title: &str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let active = depth == self.designer.path.len();
        div()
            .id(("bsb-crumb", depth))
            .debug_selector(move || format!("bsb-crumb-{depth}"))
            .px(unit(4.))
            .text_color(rgb(if active {
                palette::BRIGHT
            } else {
                palette::MUTED
            }))
            .cursor_pointer()
            .truncate()
            .child(title.to_owned())
            .on_click(cx.listener(move |s, _, window, cx| s.navigate(depth, window, cx)))
    }
}

fn draw_selection(
    layout: &Layout,
    selection: &[String],
    origin: Point<Pixels>,
    z: f32,
    w: &mut Window,
) {
    let bounds = |r: Rect| {
        Bounds::new(
            origin + point(px(r.x * z), px(r.y * z)),
            size(px(r.w * z), px(r.h * z)),
        )
    };
    for item in layout
        .items
        .iter()
        .filter(|i| selection.contains(&i.widget.id))
    {
        let color = rgb(palette::FOCUS);
        w.paint_quad(quad(
            bounds(item.outer),
            px(0.),
            rgba(0),
            px(2. * z),
            color,
            BorderStyle::Solid,
        ));
        if selection.len() == 1 {
            for (_, rect) in geometry::handles(item) {
                w.paint_quad(fill(bounds(rect), color));
            }
        }
    }
}

// Clip loops to the viewport, even for a distant child on a large legacy canvas.
fn draw_grid(grid: BsbGrid, b: Bounds<Pixels>, z: f32, w: &mut Window) {
    if grid.style == BsbGridStyle::None {
        return;
    }
    let clip = w.content_mask().bounds.intersect(&b);
    let left = f32::from(clip.origin.x - b.origin.x) / z;
    let top = f32::from(clip.origin.y - b.origin.y) / z;
    let width = f32::from(clip.size.width) / z;
    let height = f32::from(clip.size.height) / z;
    let dx = grid.width.max(1) as f32;
    let dy = grid.height.max(1) as f32;
    let color = rgba(crate::style::palette::BSB_GRID);
    let mut draw = |x: f32, y: f32, width: f32, height: f32| {
        w.paint_quad(fill(
            Bounds::new(
                b.origin + point(px(x * z), px(y * z)),
                size(px(width * z), px(height * z)),
            ),
            color,
        ));
    };
    let xs = (left / dx).floor() as i64..=((left + width) / dx).ceil() as i64;
    let ys = (top / dy).floor() as i64..=((top + height) / dy).ceil() as i64;
    if grid.style == BsbGridStyle::Line {
        for i in xs {
            draw(i as f32 * dx, top, 1., height);
        }
        for j in ys {
            draw(left, j as f32 * dy, width, 1.);
        }
    } else {
        // Dense dots coalesce below display resolution. Thin the visual grid
        // by a whole-number stride without changing the authored snap step.
        let count = (width / dx) * (height / dy);
        let stride = ((count / 32000.).sqrt().ceil() as usize).max(1);
        for i in xs.filter(|i| i.rem_euclid(stride as i64) == 0) {
            for j in ys.clone().filter(|j| j.rem_euclid(stride as i64) == 0) {
                draw(i as f32 * dx - 1., j as f32 * dy - 1., 2., 2.);
            }
        }
    }
}
