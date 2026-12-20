use super::Keyboard;
use crate::style::{palette, unit};
use gpui_kit::*;
use std::{cell::Cell, rc::Rc};

const LOW: u8 = 21;
const HIGH: u8 = 108;
const WHITE_COUNT: f32 = 52.;
const BLACK_WIDTH: f32 = 5. / 6.;
const BLACK_HEIGHT: f32 = 5. / 8.;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub(super) bounds: Bounds<Pixels>,
}

impl Layout {
    pub(super) fn keys(self, black: bool) -> impl Iterator<Item = (u8, Bounds<Pixels>)> {
        let white_width = self.bounds.size.width / WHITE_COUNT;
        let black_width = (white_width * BLACK_WIDTH).floor().max(px(1.));
        let black_offset = (black_width / 2.).floor();
        let black_height = (self.bounds.size.height * BLACK_HEIGHT).floor();
        let mut whites = 0;
        (LOW..=HIGH).filter_map(move |note| {
            let x = white_width * whites as f32;
            let white = matches!(note % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11);
            if white {
                whites += 1;
            }
            if white == black {
                return None;
            }
            let (left, width, height) = if black {
                ((x - black_offset).round(), black_width, black_height)
            } else {
                let left = x.round();
                let right = (white_width * whites as f32).round();
                (left, right - left, self.bounds.size.height)
            };
            Some((
                note,
                Bounds::new(
                    self.bounds.origin + point(left, px(0.)),
                    size(width, height),
                ),
            ))
        })
    }

    pub(super) fn note_at(self, position: Point<Pixels>) -> Option<u8> {
        self.keys(true)
            .chain(self.keys(false))
            .find_map(|(note, bounds)| {
                (position.x >= bounds.left()
                    && position.x < bounds.right()
                    && position.y >= bounds.top()
                    && position.y < bounds.bottom())
                .then_some(note)
            })
    }

    fn paint(self, pressed: [bool; 128], window: &mut Window) {
        let edge = rgb(crate::style::palette::KEYBOARD_EDGE);
        window.paint_quad(fill(self.bounds, edge));
        for (note, bounds) in self.keys(false) {
            let color = if pressed[usize::from(note)] {
                crate::style::palette::KEYBOARD_WHITE_PRESSED
            } else {
                palette::BRIGHT
            };
            let inset = px(1.);
            if bounds.size.width > inset && bounds.size.height > inset * 2. {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(inset, inset),
                        size(bounds.size.width - inset, bounds.size.height - inset * 2.),
                    ),
                    rgb(color),
                ));
            }
        }
        for (note, bounds) in self.keys(true) {
            let color = if pressed[usize::from(note)] {
                crate::style::palette::KEYBOARD_BLACK_PRESSED
            } else {
                palette::BACKGROUND
            };
            window.paint_quad(quad(
                bounds,
                px(0.),
                rgb(color),
                px(1.),
                edge,
                BorderStyle::Solid,
            ));
        }
        // The outermost white key also needs its right edge.
        if self.bounds.size.width >= px(1.) {
            window.paint_quad(fill(
                Bounds::new(
                    point(self.bounds.right() - px(1.), self.bounds.top()),
                    size(px(1.), self.bounds.size.height),
                ),
                edge,
            ));
        }
    }
}

impl Keyboard {
    pub(super) fn piano(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let measured = Rc::new(Cell::new(None::<Layout>));
        let weak = cx.weak_entity();
        let resizing = weak.clone();
        let press_bounds = self.mouse.as_ref().map(|pointer| pointer.layout);
        let pressed = self.pressed();
        div()
            .id("virtual-keyboard-piano")
            .debug_selector(|| "virtual-keyboard-piano".into())
            .role(Role::Group)
            .aria_label("Virtual Keyboard piano")
            .track_focus(&self.focus)
            .min_h(unit(100.))
            .min_w_0()
            .w_full()
            .flex_1()
            .cursor_pointer()
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener({
                    let measured = measured.clone();
                    move |this, event: &MouseDownEvent, window, cx| {
                        if this.in_host(window)
                            && let Some(layout) = measured.get()
                        {
                            this.focus.focus(window, cx);
                            this.mouse = Some(super::Pointer {
                                layout: layout.bounds,
                                note: None,
                                held: None,
                            });
                            this.move_pointer(layout, event.position, cx);
                            cx.stop_propagation();
                        }
                    }
                }),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let layout = Layout { bounds };
                        measured.set(Some(layout));
                        if let Some(prior) = press_bounds.filter(|prior| *prior != bounds) {
                            cx.defer(move |cx| {
                                let _ = resizing.update(cx, |this, cx| {
                                    if this
                                        .mouse
                                        .as_ref()
                                        .is_some_and(|pointer| pointer.layout == prior)
                                    {
                                        this.end_pointer(cx);
                                    }
                                });
                            });
                        }
                        layout
                    },
                    move |_, layout, window, _| {
                        layout.paint(pressed, window);
                        let moving = weak.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && let Some(view) = moving.upgrade().filter(|view| {
                                    let this = view.read(cx);
                                    this.mouse.is_some() && this.active_in(window)
                                })
                            {
                                view.update(cx, |this, cx| {
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        this.move_pointer(layout, event.position, cx);
                                    } else {
                                        this.end_pointer(cx);
                                    }
                                });
                            }
                        });
                        let releasing = weak.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && event.button == MouseButton::Left
                                && let Some(view) = releasing.upgrade().filter(|view| {
                                    let this = view.read(cx);
                                    this.mouse.is_some() && this.active_in(window)
                                })
                            {
                                view.update(cx, Keyboard::end_pointer);
                            }
                        });
                        let leaving = weak.clone();
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && let Some(view) = leaving.upgrade().filter(|view| {
                                    let this = view.read(cx);
                                    this.mouse.is_some() && this.active_in(window)
                                })
                            {
                                view.update(cx, Keyboard::end_pointer);
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}
