//! One height preview per timeline. The press owns revision and geometry
//! until completion, and the window-level capture survives moving the grip.
use super::*;
use blue_data::project::LayerHeightUpdate;

/// Pointer drags resize the visible edge. Keys adjust the authored height
/// independently of the minimum needed to display overlapping objects.
#[derive(Clone, Copy)]
pub(super) struct ResizeEdge {
    authored: u64,
    start: u64,
    minimum: u64,
}

impl ResizeEdge {
    pub(super) fn new(authored: u64, minimum: u64) -> Self {
        let minimum = minimum.max(MIN_HEIGHT as u64);
        Self {
            authored,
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
        let LayerMode::Resize { edges, delta, .. } = &activity.mode else {
            return 0.;
        };
        let lost = edges
            .values()
            .map(|edge| edge.start.saturating_sub(edge.at(*delta)) as f32)
            .sum();
        crate::style::rem_value(lost)
    }

    pub(in crate::workbench::timeline) fn layer_height(&self, layer: &TimelineLayer) -> f32 {
        let preview = self.layer_activity.as_ref().and_then(|activity| {
            let LayerMode::Resize { edges, delta, .. } = &activity.mode else {
                return None;
            };
            edges.get(&layer.key).map(|edge| edge.at(*delta))
        });
        crate::style::rem_value(preview.unwrap_or(layer.height) as f32)
    }

    pub(in crate::workbench::timeline) fn layer_wheel(
        &mut self,
        scope: &LayerScope,
        track: bool,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if score_wheel(event, cfg!(target_os = "macos")) != ScoreWheel::Height {
            return;
        }
        let dy = event.delta.pixel_delta(px(60.)).y;
        cx.stop_propagation();
        self.wheel_zoom = px(0.);
        if dy == px(0.)
            || !self.curve_host(window, cx)
            || window.has_active_dialog(cx)
            || self.layer_activity.is_some()
            || self.inline_draft_blocked(cx)
        {
            return;
        }
        let Some(layer) = self
            .layer_in_scope(scope, cx)
            .filter(|row| row.default_height.is_some())
        else {
            return;
        };
        let mut presets = (1..=if track { 10 } else { 9 }).map(|i| i * 22_u64);
        let next = if dy < px(0.) {
            presets.find(|height| *height > layer.height)
        } else {
            presets.rfind(|height| *height < layer.height)
        };
        if let Some(height) = next
            && self.prepare_layer_input(window, cx)
        {
            self.commit_layer(
                scope,
                LayerEdit::SetHeight {
                    height: height as i64,
                },
                cx,
            );
        }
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
        // Settling a field can change both revision and row geometry.
        // Leave it intact for Enter, Escape or the normal Save path.
        if self.layer_activity.is_some()
            || self.inline_draft_blocked(cx)
            || !self.prepare_layer_input(window, cx)
        {
            return;
        }
        let Some(_) = self
            .layer_in_scope(scope, cx)
            .filter(|l| l.default_height.is_some())
        else {
            return;
        };
        let mut edges = HashMap::from([(scope.target.clone(), edge)]);
        if self.layer_selection.contains(&scope.target) && self.layer_selection.keys.len() > 1 {
            for section in self.sections() {
                for row in section.layers {
                    if row.key == scope.target || !self.layer_selection.contains(&row.key) {
                        continue;
                    }
                    if !section.placement_enabled || row.default_height.is_none() {
                        return;
                    }
                    let objects = row
                        .objects
                        .iter()
                        .map(|item| (item.start_beat, item.duration_beats));
                    let clips = row
                        .clips
                        .iter()
                        .filter_map(|clip| clip.start_beat.zip(clip.duration_beats));
                    let (_, count) = axis.lanes(objects.chain(clips));
                    edges.insert(
                        row.key.clone(),
                        ResizeEdge::new(row.height, count as u64 * 18),
                    );
                }
            }
            if edges.len() != self.layer_selection.keys.len() {
                return;
            }
        }
        // Keep the clicked grip focused after release. Other handles retain their
        // own tab stops, so keyboard commands never inherit the pointer selection.
        let focus = cx.focus_handle().tab_stop(true);
        // A resize owns a new gesture even if it ends with Escape and no wheel events.
        self.wheel_zoom = px(0.);
        self.resize_focus = Some((scope.target.clone(), focus.clone()));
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
                edges,
                delta: 0.,
                focus: focus.clone(),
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
                delta: preview,
                ..
            } = &mut activity.mode
        {
            let delta = (y - *origin) / crate::style::scale(space.rem);
            let next = f32::from(delta).round();
            if next != *preview {
                *preview = next;
                cx.notify();
            }
        }
    }

    pub(in crate::workbench::timeline) fn layer_resizing(&self) -> bool {
        matches!(
            self.layer_activity.as_ref().map(|g| &g.mode),
            Some(LayerMode::Resize { .. })
        )
    }

    fn release_layer_resize(&mut self, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        self.update_layer_resize(y, window, cx);
        if let Some(activity) = self.layer_activity.take()
            && let LayerMode::Resize { edges, delta, .. } = activity.mode
        {
            // A clamped handle can stay put while its siblings move. Anchor
            // the single publication at the first changed row in score order.
            let mut scope = activity.scope;
            let mut updates = Vec::new();
            for row in self
                .sections()
                .into_iter()
                .flat_map(|section| section.layers)
            {
                let Some(edge) = edges.get(&row.key) else {
                    continue;
                };
                let height = edge.at(delta);
                if height != edge.start {
                    if updates.is_empty() {
                        scope.target = row.key.clone();
                    }
                    updates.push(LayerHeightUpdate {
                        target: row.key.to_opaque_id(),
                        height: height as i64,
                    });
                }
            }
            match updates.as_slice() {
                [] => (),
                [one] if edges.len() == 1 => {
                    self.commit_layer(&scope, LayerEdit::SetHeight { height: one.height }, cx)
                }
                _ => self.commit_layer(&scope, LayerEdit::SetHeights { updates }, cx),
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
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && weak.upgrade().is_some_and(|t| t.read(cx).layer_resizing())
                    {
                        cx.stop_propagation();
                    }
                });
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
        let current = edge.authored as i64;
        let grip = div()
            .id("layer-resize")
            .debug_selector(move || position.selector("layer-resize"))
            .size_full()
            .tab_index(0)
            .when_some(
                self.resize_focus
                    .as_ref()
                    .filter(|(key, _)| *key == scope.target),
                |grip, (_, focus)| grip.track_focus(focus),
            )
            .aria_label(format!("Resize layer height, {current} pixels"))
            .focus_visible(|style| style.bg(rgb(palette::FOCUS)))
            .cursor_row_resize()
            .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                let mods = e.keystroke.modifiers;
                if mods.control
                    || mods.platform
                    || mods.alt
                    || !s.curve_host(w, cx)
                    || w.has_active_dialog(cx)
                {
                    return;
                }
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    if !s.layer_resizing() {
                        w.dispatch_action(Box::new(gpui_kit::component::menu::ShowContextMenu), cx);
                    }
                    return;
                }
                let step = if mods.shift { 10 } else { 1 };
                let next = match e.keystroke.key.as_str() {
                    "up" => current - step,
                    "down" => current + step,
                    "home" => MIN_HEIGHT,
                    "end" => MAX_HEIGHT,
                    _ => return,
                }
                .clamp(MIN_HEIGHT, MAX_HEIGHT);
                cx.stop_propagation();
                if !s.layer_resizing() && next != current && s.prepare_layer_input(w, cx) {
                    s.commit_layer(&keyboard, LayerEdit::SetHeight { height: next }, cx);
                }
            }))
            .tooltip(move |window, cx| {
                crate::style::hint(format!("Layer height · {current}px")).build(window, cx)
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
}
