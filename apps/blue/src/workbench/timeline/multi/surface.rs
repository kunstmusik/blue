//! The marquee uses the same measured Score rows as the placed bars.
use super::*;

impl RangeLayout {
    pub(in crate::workbench::timeline) fn measure(
        &self,
        target: AutomationRangeRow,
        items: Vec<RangeItem>,
    ) -> impl IntoElement + use<> {
        let rows = self.0.clone();
        canvas(
            move |bounds, _, _| {
                rows.borrow_mut().push(Row {
                    target,
                    bounds,
                    items,
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl Timeline {
    pub(in crate::workbench::timeline) fn multi_surface(
        &self,
        layout: RangeLayout,
        axis: Axis,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.curves.mode != curves::ScoreMode::MultiLine {
            return None;
        }
        let transport = self.project.read(cx).transport()?;
        let document = transport.patch.document.clone();
        let revision = transport.patch.revision;
        let path = self.path.clone();
        let selection = self.multi.visual_selection();
        let active = self.multi.active();
        let scroll = self.scroll.clone();
        let timeline = cx.weak_entity();
        Some(
            canvas(
                move |_, window, _| {
                    let rows = Rc::from(std::mem::take(&mut *layout.0.borrow_mut()));
                    let frame = Frame {
                        scope: Scope {
                            host: window.window_handle(),
                            document,
                            revision,
                            path,
                        },
                        space: DragSpace {
                            axis,
                            rem: window.rem_size(),
                        },
                        viewport: scroll.bounds(),
                        window_size: window.viewport_size(),
                        offset: scroll.offset(),
                        rows,
                    };
                    let bounds = Bounds::from_corners(
                        frame.rows.first()?.bounds.origin,
                        frame.rows.last()?.bounds.bottom_right(),
                    )
                    .intersect(&window.content_mask().bounds);
                    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                        return None;
                    }
                    let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                    let marquee = selection
                        .as_ref()
                        .and_then(|selection| frame.marquee(selection));
                    let cursors = marquee.map(|rect| marquee_cursors(&frame, rect, bounds, window));
                    Some((frame, hitbox, marquee, cursors))
                },
                move |_, measured, window, _| {
                    if let Some((frame, hitbox, marquee, cursors)) = measured {
                        if let Some(rect) = marquee {
                            window.paint_quad(quad(
                                rect,
                                px(0.),
                                rgb(palette::PRIMARY).opacity(0.15),
                                px(1.),
                                rgb(palette::PRIMARY).opacity(0.7),
                                BorderStyle::Solid,
                            ));
                        }
                        for (hitbox, cursor) in cursors.into_iter().flatten().flatten() {
                            window.set_cursor_style(cursor, &hitbox);
                        }
                        let press = timeline.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble
                                && event.button == MouseButton::Left
                                && hitbox.is_hovered(window)
                            {
                                if !active {
                                    let _ = press.update(cx, |view, cx| {
                                        view.begin_multi_line(frame.clone(), event, window, cx)
                                    });
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        });
                    }
                    capture(timeline, window);
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

fn marquee_cursors(
    frame: &Frame,
    rect: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    window: &mut Window,
) -> [Option<(Hitbox, CursorStyle)>; 3] {
    let pad = frame.edge_pad(rect.size.width);
    let left = rect.left();
    let right = rect.right();
    [
        (left - pad, left + pad, CursorStyle::ResizeLeftRight),
        (left + pad, right - pad, CursorStyle::ClosedHand),
        (right - pad, right + pad, CursorStyle::ResizeLeftRight),
    ]
    .map(|(from, to, cursor)| {
        let area = Bounds::from_corners(point(from, rect.top()), point(to, rect.bottom()))
            .intersect(&clip);
        (area.size.width > px(0.) && area.size.height > px(0.))
            .then(|| (window.insert_hitbox(area, HitboxBehavior::Normal), cursor))
    })
}

fn capture(timeline: WeakEntity<Timeline>, window: &mut Window) {
    let host = window.window_handle();
    let owns = move |timeline: &WeakEntity<Timeline>, cx: &App| {
        timeline.upgrade().is_some_and(|view| {
            view.read(cx)
                .multi
                .gesture
                .as_ref()
                .is_some_and(|g| g.frame.scope.host == host)
        })
    };
    let target = timeline.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && owns(&target, cx) {
            let _ = target.update(cx, |view, cx| {
                if event.dragging() {
                    view.update_multi_line(
                        Pointer {
                            position: event.position,
                            modifiers: event.modifiers,
                        },
                        window,
                        cx,
                    );
                } else {
                    view.cancel_multi_line(cx);
                }
            });
            cx.stop_propagation();
        }
    });
    let target = timeline.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left && owns(&target, cx)
        {
            let _ = target.update(cx, |view, cx| {
                view.finish_multi_line(
                    Pointer {
                        position: event.position,
                        modifiers: event.modifiers,
                    },
                    window,
                    cx,
                );
            });
            cx.stop_propagation();
        }
    });
    let target = timeline.clone();
    window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && owns(&target, cx) {
            let _ = target.update(cx, |view, cx| view.cancel_multi_line(cx));
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && owns(&timeline, cx) {
            let _ = timeline.update(cx, |view, cx| view.cancel_multi_line(cx));
        }
    });
}
