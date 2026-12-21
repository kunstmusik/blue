//! Source-frame trim gestures owned by the selected Track waveform.
use super::super::{Action, Request, Scope, Selection, SoundObjectEditor, State};
use crate::style::unit;
use blue_data::project::AudioClipEdit;
use gpui_kit::*;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    In,
    Out,
}

#[derive(Clone, PartialEq)]
pub(super) struct Plot {
    pub bounds: Bounds<Pixels>,
    pub visible: Range<f64>,
    pub source: Range<f64>,
    pub duration: f64,
    pub rate: u32,
}

impl Plot {
    fn edge_at(&self, position: Point<Pixels>, slop: Pixels) -> Option<Edge> {
        if !self.bounds.contains(&position) || self.bounds.size.width <= px(0.) {
            return None;
        }
        [Edge::In, Edge::Out]
            .into_iter()
            .filter_map(|edge| {
                let distance = (position.x - self.edge_x(edge)?).abs();
                (distance <= slop).then_some((distance, edge))
            })
            .min_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(_, edge)| edge)
    }

    fn edge_x(&self, edge: Edge) -> Option<Pixels> {
        let second = self.second(edge);
        if second < self.visible.start || second > self.visible.end {
            return None;
        }
        let ratio = (second - self.visible.start) / self.span();
        let width = self.bounds.size.width;
        Some(self.bounds.left() + (width * ratio as f32).min(width - px(1.)))
    }

    pub(super) fn hitboxes(&self, window: &mut Window) -> [Option<Hitbox>; 2] {
        let visible_bounds = self.bounds.intersect(&window.content_mask().bounds);
        let slop = unit(7.).to_pixels(window.rem_size());
        [Edge::In, Edge::Out].map(|edge| {
            let x = self.edge_x(edge)?;
            let bounds = Bounds::from_corners(
                point(x - slop, visible_bounds.top()),
                point(x + slop, visible_bounds.bottom()),
            )
            .intersect(&visible_bounds);
            (bounds.size.width > px(0.) && bounds.size.height > px(0.))
                .then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal))
        })
    }

    fn span(&self) -> f64 {
        self.visible.end - self.visible.start
    }

    fn second(&self, edge: Edge) -> f64 {
        match edge {
            Edge::In => self.source.start,
            Edge::Out => self.source.end,
        }
    }

    fn trim(&self, edge: Edge, motion: Pixels) -> Option<Range<f64>> {
        let width = self.bounds.size.width;
        if motion == px(0.) || width <= px(0.) || self.rate == 0 {
            return None;
        }
        let rate = f64::from(self.rate);
        let time = self.second(edge) + f64::from(motion / width) * self.span();
        let frames = (time * rate).round();
        let mut range = self.source.clone();
        match edge {
            Edge::In => {
                let limit = (range.end * rate + 1e-9).floor() - 1.;
                if limit < 0. {
                    return None;
                }
                range.start = frames.clamp(0., limit) / rate;
            }
            Edge::Out => {
                let limit = (range.start * rate - 1e-9).ceil() + 1.;
                let last = (self.duration * rate).round();
                if limit > last {
                    return None;
                }
                range.end = frames.clamp(limit, last) / rate;
            }
        }
        let delta = match edge {
            Edge::In => range.start - self.source.start,
            Edge::Out => range.end - self.source.end,
        };
        (delta * f64::from(motion) > 0. && range.start < range.end).then_some(range)
    }
}

pub(in crate::workbench::sound_object_editor) struct Gesture {
    plot: Plot,
    scope: Scope,
    edge: Edge,
    pressed_x: Pixels,
    preview: Range<f64>,
    _activation: Subscription,
    _blur: Subscription,
}

impl Gesture {
    pub(super) fn preview<'a>(&'a self, track: &State, window: &Window) -> Option<&'a Range<f64>> {
        (self.scope.host == window.window_handle()
            && window.is_window_active()
            && track.wave_focus.is_focused(window))
        .then_some(&self.preview)
    }
}

impl SoundObjectEditor {
    pub(in crate::workbench) fn cancel_waveform_drag(&mut self) -> bool {
        self.track_clip
            .as_mut()
            .is_some_and(|state| state.range_drag.take().is_some())
    }

    pub(in crate::workbench::sound_object_editor) fn waveform_drag_focused(
        &self,
        window: &Window,
    ) -> bool {
        self.host == window.window_handle()
            && self.track_clip.as_ref().is_some_and(|state| {
                state.range_drag.is_some() && state.wave_focus.is_focused(window)
            })
    }

    fn press_waveform_edge(
        &mut self,
        selection: &Selection,
        presentation: u64,
        plot: &Plot,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.project_editable || self.inspector_pending || self.track_field_pending(cx) {
            return;
        }
        if let Some(scope) = self.track_scope(selection, presentation, window, cx)
            && let Some(state) = &mut self.track_clip
            && let Some(edge) = plot.edge_at(event.position, unit(7.).to_pixels(window.rem_size()))
        {
            let focus = state.wave_focus.clone();
            window.focus(&focus, cx);
            let activation = cx.observe_window_activation(window, |editor, window, cx| {
                if !window.is_window_active() && editor.cancel_waveform_drag() {
                    cx.notify();
                }
            });
            let blur = cx.on_blur(&focus, window, |editor, _, cx| {
                if editor.cancel_waveform_drag() {
                    cx.notify();
                }
            });
            state.range_drag = Some(Gesture {
                scope,
                edge,
                plot: plot.clone(),
                pressed_x: event.position.x,
                preview: plot.source.clone(),
                _activation: activation,
                _blur: blur,
            });
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn move_waveform_edge(
        &mut self,
        plot: &Plot,
        position: Point<Pixels>,
        release: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &mut self.track_clip else {
            return;
        };
        let focused = state.wave_focus.is_focused(window);
        let Some(mut drag) = state.range_drag.take() else {
            return;
        };
        if &drag.plot != plot
            || !focused
            || !window.is_window_active()
            || !self.track_scope_current(&drag.scope, window, cx)
            || self.track_field_pending(cx)
            || self.inspector_pending
        {
            cx.notify();
            return;
        }
        let range = plot.trim(drag.edge, position.x - drag.pressed_x);
        if !release {
            let preview = range.unwrap_or_else(|| plot.source.clone());
            let changed = drag.preview != preview;
            drag.preview = preview;
            if let Some(state) = &mut self.track_clip {
                state.range_drag = Some(drag);
            }
            if changed {
                cx.notify();
            }
            return;
        }
        cx.stop_propagation();
        if let Some(range) = range
            && let Some(state) = &self.track_clip
        {
            let edit = AudioClipEdit::SetSourceRange {
                start_seconds: range.start,
                end_seconds: Some(range.end),
            };
            match self.checked_track_edit(edit, state, cx) {
                Ok(patch) => cx.emit(Request::TrackClip(drag.scope, Action::Edit(patch))),
                Err(error) => self.track_field_error(error, cx),
            }
        }
        cx.notify();
    }
}

pub(super) fn input(
    entity: WeakEntity<SoundObjectEditor>,
    selection: Selection,
    presentation: u64,
    plot: Plot,
    hitboxes: [Option<Hitbox>; 2],
    window: &mut Window,
) {
    for hitbox in hitboxes.iter().flatten() {
        window.set_cursor_style(CursorStyle::ResizeLeftRight, hitbox);
    }
    let down = entity.clone();
    let pressed = plot.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && hitboxes
                .iter()
                .flatten()
                .any(|hitbox| hitbox.is_hovered(window))
        {
            _ = down.update(cx, |editor, cx| {
                editor.press_waveform_edge(&selection, presentation, &pressed, event, window, cx);
            });
        }
    });
    let pointer = entity.clone();
    let moving = plot.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && let Some(editor) = pointer.upgrade()
            && editor.read(cx).host == window.window_handle()
            && editor
                .read(cx)
                .track_clip
                .as_ref()
                .is_some_and(|state| state.range_drag.is_some())
        {
            editor.update(cx, |editor, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    editor.move_waveform_edge(&moving, event.position, false, window, cx);
                } else if editor.cancel_waveform_drag() {
                    cx.notify();
                }
            });
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && let Some(editor) = entity.upgrade()
            && editor.read(cx).host == window.window_handle()
            && editor
                .read(cx)
                .track_clip
                .as_ref()
                .is_some_and(|state| state.range_drag.is_some())
        {
            editor.update(cx, |editor, cx| {
                editor.move_waveform_edge(&plot, event.position, true, window, cx);
            });
        }
    });
}
