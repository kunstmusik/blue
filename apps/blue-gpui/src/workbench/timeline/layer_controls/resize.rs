//! One height preview per timeline. The press owns revision and geometry
//! until completion, and the window-level capture survives moving the grip.
use super::*;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};

/// Both pointer and keyboard resize the visible edge. A blocked or
/// round-trip gesture leaves any smaller authored height untouched.
#[derive(Clone, Copy)]
pub(super) struct ResizeEdge {
    start: u64,
    minimum: u64,
}

impl ResizeEdge {
    pub(super) fn new(authored: u64, minimum: u64) -> Self {
        let minimum = minimum.max(MIN_HEIGHT as u64);
        Self {
            start: authored.max(minimum),
            minimum,
        }
    }

    fn at(self, delta: f32) -> u64 {
        if self.minimum >= MAX_HEIGHT as u64 || delta.round() == 0. {
            return self.start;
        }
        (self.start as f64 + f64::from(delta.round())).clamp(self.minimum as f64, MAX_HEIGHT as f64)
            as u64
    }
}

impl Timeline {
    pub(in crate::workbench::timeline) fn resize_spacer_height(&self) -> f32 {
        let Some(activity) = &self.layer_activity else {
            return 0.;
        };
        let LayerMode::Resize { edge, preview, .. } = activity.mode else {
            return 0.;
        };
        crate::style::rem_value(edge.start.saturating_sub(preview) as f32)
    }

    pub(in crate::workbench::timeline) fn layer_height(&self, layer: &TimelineLayer) -> f32 {
        let preview = self.layer_activity.as_ref().and_then(|activity| {
            if let LayerMode::Resize { preview, .. } = &activity.mode
                && activity.scope.target == layer.key
            {
                Some(*preview)
            } else {
                None
            }
        });
        crate::style::rem_value(preview.unwrap_or(layer.height) as f32)
    }

    fn start_layer_resize(
        &mut self,
        scope: &LayerScope,
        axis: Axis,
        origin: Pixels,
        edge: ResizeEdge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prepare_layer_input(window, cx) {
            return;
        }
        let Some(_) = self
            .layer_in_scope(scope, cx)
            .filter(|l| l.default_height.is_some())
        else {
            return;
        };
        let focus = self.placement_focus.clone();
        window.focus(&focus, cx);
        self.layer_activity = Some(LayerActivity {
            scope: scope.clone(),
            mode: LayerMode::Resize {
                space: DragSpace {
                    axis,
                    rem: window.rem_size(),
                },
                viewport: self.scroll.bounds(),
                scroll: self.scroll.offset(),
                origin,
                edge,
                preview: edge.start,
                _guard: DragGuard::new(&focus, window, cx, Self::cancel_layer_activity),
            },
            _escape: self.layer_escape(window, cx),
        });
        cx.notify();
    }

    fn update_layer_resize(&mut self, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_layer_activity(window, cx);
        if let Some(activity) = &mut self.layer_activity
            && let LayerMode::Resize {
                space,
                origin,
                edge,
                preview,
                ..
            } = &mut activity.mode
        {
            let delta = (y - *origin) / crate::style::scale(space.rem);
            let next = edge.at(f32::from(delta));
            if next != *preview {
                *preview = next;
                cx.notify();
            }
        }
    }

    fn layer_resizing(&self) -> bool {
        matches!(
            self.layer_activity.as_ref().map(|g| &g.mode),
            Some(LayerMode::Resize { .. })
        )
    }

    fn release_layer_resize(&mut self, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        self.update_layer_resize(y, window, cx);
        if let Some(activity) = self.layer_activity.take()
            && let LayerMode::Resize { edge, preview, .. } = activity.mode
        {
            if preview != edge.start {
                self.commit_layer(
                    &activity.scope,
                    LayerEdit::SetHeight {
                        height: preview as i64,
                    },
                    cx,
                );
            }
            cx.notify();
        }
    }

    pub(in crate::workbench::timeline) fn layer_resize_events(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let timeline = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let weak = timeline.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && weak.upgrade().is_some_and(|t| t.read(cx).layer_resizing())
                    {
                        let _ = weak.update(cx, |s, cx| {
                            if e.pressed_button == Some(MouseButton::Left) {
                                s.update_layer_resize(e.position.y, window, cx);
                            } else {
                                s.cancel_layer_activity(cx);
                            }
                            cx.stop_propagation();
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && e.button == MouseButton::Left
                        && weak.upgrade().is_some_and(|t| t.read(cx).layer_resizing())
                    {
                        let _ = weak.update(cx, |s, cx| {
                            s.release_layer_resize(e.position.y, window, cx);
                            cx.stop_propagation();
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && weak.upgrade().is_some_and(|t| t.read(cx).layer_resizing())
                    {
                        let _ = weak.update(cx, |s, cx| s.cancel_layer_activity(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }

    pub(super) fn layer_resize_handle(
        &self,
        position: LayerPosition,
        edge: ResizeEdge,
        scope: &LayerScope,
        axis: Axis,
        cx: &Context<Self>,
    ) -> Div {
        let target = scope.clone();
        let keyboard = scope.clone();
        let current = edge.start;
        let grip = div()
            .id("layer-resize")
            .debug_selector(move || position.selector("layer-resize"))
            .size_full()
            .tab_index(0)
            .aria_label(format!("Resize layer height, {current} pixels"))
            .focus_visible(|style| style.bg(rgb(palette::FOCUS)))
            .cursor_row_resize()
            .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                let step = if e.keystroke.modifiers.shift { 10. } else { 1. };
                let next = match e.keystroke.key.as_str() {
                    "up" => edge.at(-step),
                    "down" => edge.at(step),
                    "home" => edge.at(f32::NEG_INFINITY),
                    "end" => edge.at(f32::INFINITY),
                    _ => return,
                };
                cx.stop_propagation();
                if next != current && s.prepare_layer_input(w, cx) {
                    s.commit_layer(
                        &keyboard,
                        LayerEdit::SetHeight {
                            height: next as i64,
                        },
                        cx,
                    );
                }
            }))
            .tooltip(move |window, cx| {
                Tooltip::new(format!("Layer height · {current}px")).build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    s.start_layer_resize(&target, axis, e.position.y, edge, w, cx);
                }),
            );
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(unit(4.))
            .child(grip)
    }

    pub(super) fn layer_height_menu(
        &self,
        header: Stateful<Div>,
        current: u64,
        scope: &LayerScope,
        context: LayerContext,
        cx: &Context<Self>,
    ) -> AnyElement {
        let menu_target = scope.clone();
        let timeline = cx.weak_entity();
        let count = if matches!(context, LayerContext::Track) {
            10
        } else {
            9
        };
        header
            .context_menu(move |mut menu, _, _| {
                for step in 1..=count {
                    let height = step * MIN_HEIGHT;
                    menu = menu.item(height_item(
                        &timeline,
                        &menu_target,
                        format!("{height}px"),
                        LayerEdit::SetHeight { height },
                        height as u64 == current,
                    ));
                }
                let target = menu_target.clone();
                let edit_timeline = timeline.clone();
                menu.separator()
                    .item(PopupMenuItem::new("Set Custom Height…").on_click(
                        move |_, window, cx| {
                            let _ = edit_timeline.update(cx, |s, cx| {
                                s.start_layer_draft(&target, DraftKind::Height, window, cx)
                            });
                        },
                    ))
                    .item(height_item(
                        &timeline,
                        &menu_target,
                        "Reset Height to Default".into(),
                        LayerEdit::ResetHeight,
                        false,
                    ))
            })
            .into_any_element()
    }
}

fn height_item(
    timeline: &WeakEntity<Timeline>,
    scope: &LayerScope,
    label: String,
    edit: LayerEdit,
    checked: bool,
) -> PopupMenuItem {
    let timeline = timeline.clone();
    let scope = scope.clone();
    PopupMenuItem::new(label)
        .checked(checked)
        .on_click(move |_, window, cx| {
            let _ = timeline.update(cx, |s, cx| {
                if s.prepare_layer_input(window, cx) {
                    s.commit_layer(&scope, edit.clone(), cx);
                }
            });
        })
}
