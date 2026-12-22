//! Source-frame trim, slip, and fade gestures owned by the selected Track waveform.
use super::super::{Action, Request, Scope, Selection, SoundObjectEditor, State};
use crate::style::unit;
use blue_data::project::AudioClipEdit;
use gpui_kit::*;
use std::ops::Range;

pub(super) const FADE_STRIP_HEIGHT: f32 = 16.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Handle {
    In,
    Out,
    Slip,
    FadeIn,
    FadeOut,
}

impl Handle {
    fn cursor(self) -> CursorStyle {
        match self {
            Self::Slip => CursorStyle::OpenHand,
            Self::In | Self::Out | Self::FadeIn | Self::FadeOut => CursorStyle::ResizeLeftRight,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Preview {
    pub source: Range<f64>,
    pub fade_in: f64,
    pub fade_out: f64,
}

#[derive(Clone, PartialEq)]
pub(super) struct Plot {
    pub bounds: Bounds<Pixels>,
    pub visible: Range<f64>,
    pub source: Range<f64>,
    pub duration: f64,
    pub rate: u32,
    pub fade_in: f64,
    pub fade_out: f64,
    pub fade_duration: f64,
    pub reverse: bool,
}

impl Plot {
    fn output_per_source(&self) -> f64 {
        let span = self.source.end - self.source.start;
        if self.fade_duration > 0. && span > 0. {
            self.fade_duration / span
        } else {
            1.
        }
    }

    pub(super) fn fade_second(&self, fade_in: bool) -> f64 {
        let ratio = self.output_per_source();
        if fade_in {
            let delta = self.fade_in / ratio;
            if self.reverse {
                (self.source.end - delta).clamp(self.source.start, self.source.end)
            } else {
                (self.source.start + delta).clamp(self.source.start, self.source.end)
            }
        } else {
            let delta = self.fade_out / ratio;
            if self.reverse {
                (self.source.start + delta).clamp(self.source.start, self.source.end)
            } else {
                (self.source.end - delta).clamp(self.source.start, self.source.end)
            }
        }
    }

    fn can_slip(&self) -> bool {
        if self.rate == 0 {
            return false;
        }
        let rate = f64::from(self.rate);
        let start = (self.source.start * rate).round();
        let end = (self.source.end * rate).round();
        let last = (self.duration * rate).round();
        end - start > 0. && end - start < last
    }

    fn raw_x(&self, second: f64) -> Pixels {
        let ratio = (second - self.visible.start) / self.span();
        self.bounds.left() + self.bounds.size.width * ratio as f32
    }

    fn fade_priority(&self, position_x: Pixels) -> [Handle; 2] {
        // When both fades meet at the same pixel, prefer the handle that can move
        // so dragging never deadlocks at fade_in == 0, fade_out == fade_duration.
        if self.fade_in == 0. && self.fade_out > 0. {
            [Handle::FadeOut, Handle::FadeIn]
        } else if self.fade_out == 0. && self.fade_in > 0. {
            [Handle::FadeIn, Handle::FadeOut]
        } else if self.fade_in + self.fade_out >= self.fade_duration - 1e-6 {
            let anchor = self.clamped_x(self.fade_second(true));
            let left_wins = position_x < anchor;
            if left_wins ^ self.reverse {
                [Handle::FadeIn, Handle::FadeOut]
            } else {
                [Handle::FadeOut, Handle::FadeIn]
            }
        } else {
            [Handle::FadeIn, Handle::FadeOut]
        }
    }

    fn handle_at(
        &self,
        position: Point<Pixels>,
        slop: Pixels,
        fade_height: Pixels,
    ) -> Option<Handle> {
        if !self.bounds.contains(&position) || self.bounds.size.width <= px(0.) {
            return None;
        }
        if self.fade_duration > 0. && position.y <= self.bounds.top() + fade_height {
            let fade = self
                .fade_priority(position.x)
                .into_iter()
                .filter_map(|handle| {
                    let distance = (position.x - self.handle_x(handle)?).abs();
                    (distance <= slop).then_some((distance, handle))
                })
                .min_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, handle)| handle);
            if fade.is_some() {
                return fade;
            }
        }
        let edge = [Handle::In, Handle::Out]
            .into_iter()
            .filter_map(|handle| {
                let distance = (position.x - self.handle_x(handle)?).abs();
                (distance <= slop).then_some((distance, handle))
            })
            .min_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(_, handle)| handle);
        if edge.is_some() {
            return edge;
        }
        if self.can_slip() {
            let left = self.raw_x(self.source.start) + slop;
            let right = self.raw_x(self.source.end) - slop;
            if left < right && position.x > left && position.x < right {
                return Some(Handle::Slip);
            }
        }
        None
    }

    fn handle_x(&self, handle: Handle) -> Option<Pixels> {
        let second = match handle {
            Handle::In => self.source.start,
            Handle::Out => self.source.end,
            Handle::FadeIn => self.fade_second(true),
            Handle::FadeOut => self.fade_second(false),
            Handle::Slip => return None,
        };
        if second < self.visible.start || second > self.visible.end {
            return None;
        }
        Some(self.clamped_x(second))
    }

    fn clamped_x(&self, second: f64) -> Pixels {
        let ratio = ((second - self.visible.start) / self.span()).clamp(0., 1.);
        let width = self.bounds.size.width;
        self.bounds.left() + (width * ratio as f32).min(width - px(1.))
    }

    pub(super) fn hitboxes(&self, window: &mut Window) -> Vec<(Handle, Hitbox)> {
        let visible_bounds = self.bounds.intersect(&window.content_mask().bounds);
        let slop = unit(7.).to_pixels(window.rem_size());
        let fade_height = unit(FADE_STRIP_HEIGHT)
            .to_pixels(window.rem_size())
            .min(visible_bounds.size.height);
        let mut hitboxes = Vec::with_capacity(5);
        // Push lowest-priority first so topmost hitboxes and cursors match handle_at.
        if self.can_slip() {
            let left = (self.raw_x(self.source.start) + slop).max(visible_bounds.left());
            let right = (self.raw_x(self.source.end) - slop).min(visible_bounds.right());
            if right > left && visible_bounds.size.height > px(0.) {
                let bounds = Bounds::from_corners(
                    point(left, visible_bounds.top()),
                    point(right, visible_bounds.bottom()),
                );
                hitboxes.push((
                    Handle::Slip,
                    window.insert_hitbox(bounds, HitboxBehavior::Normal),
                ));
            }
        }
        for handle in [Handle::In, Handle::Out] {
            let Some(x) = self.handle_x(handle) else {
                continue;
            };
            let bounds = Bounds::from_corners(
                point(x - slop, visible_bounds.top()),
                point(x + slop, visible_bounds.bottom()),
            )
            .intersect(&visible_bounds);
            if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
                hitboxes.push((handle, window.insert_hitbox(bounds, HitboxBehavior::Normal)));
            }
        }
        if self.fade_duration > 0. && fade_height > px(0.) {
            let fade_bottom = (self.bounds.top() + fade_height).min(visible_bounds.bottom());
            if fade_bottom > visible_bounds.top() {
                let priority = self.fade_priority(self.bounds.center().x);
                for handle in [priority[1], priority[0]] {
                    let Some(x) = self.handle_x(handle) else {
                        continue;
                    };
                    let bounds = Bounds::from_corners(
                        point(x - slop, visible_bounds.top()),
                        point(x + slop, fade_bottom),
                    )
                    .intersect(&visible_bounds);
                    if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
                        hitboxes
                            .push((handle, window.insert_hitbox(bounds, HitboxBehavior::Normal)));
                    }
                }
            }
        }
        hitboxes
    }

    fn span(&self) -> f64 {
        self.visible.end - self.visible.start
    }

    fn second(&self, handle: Handle) -> f64 {
        match handle {
            Handle::In => self.source.start,
            Handle::Out => self.source.end,
            Handle::FadeIn => self.fade_second(true),
            Handle::FadeOut => self.fade_second(false),
            Handle::Slip => self.source.start,
        }
    }

    fn initial_preview(&self) -> Preview {
        Preview {
            source: self.source.clone(),
            fade_in: self.fade_in,
            fade_out: self.fade_out,
        }
    }

    fn apply(&self, handle: Handle, motion: Pixels) -> Option<(Preview, AudioClipEdit)> {
        let width = self.bounds.size.width;
        if motion == px(0.) || width <= px(0.) {
            return None;
        }
        let dt_source = f64::from(motion / width) * self.span();
        match handle {
            Handle::In | Handle::Out => {
                if self.rate == 0 {
                    return None;
                }
                let rate = f64::from(self.rate);
                let time = self.second(handle) + dt_source;
                let frames = (time * rate).round();
                let mut range = self.source.clone();
                match handle {
                    Handle::In => {
                        let limit = (range.end * rate + 1e-9).floor() - 1.;
                        if limit < 0. {
                            return None;
                        }
                        range.start = frames.clamp(0., limit) / rate;
                    }
                    Handle::Out => {
                        let limit = (range.start * rate - 1e-9).ceil() + 1.;
                        let last = (self.duration * rate).round();
                        if limit > last {
                            return None;
                        }
                        range.end = frames.clamp(limit, last) / rate;
                    }
                    _ => unreachable!(),
                }
                let delta = match handle {
                    Handle::In => range.start - self.source.start,
                    Handle::Out => range.end - self.source.end,
                    _ => unreachable!(),
                };
                if !(delta * f64::from(motion) > 0. && range.start < range.end) {
                    return None;
                }
                let edit = AudioClipEdit::SetSourceRange {
                    start_seconds: range.start,
                    end_seconds: Some(range.end),
                };
                Some((
                    Preview {
                        source: range,
                        fade_in: self.fade_in,
                        fade_out: self.fade_out,
                    },
                    edit,
                ))
            }
            Handle::Slip => {
                if self.rate == 0 {
                    return None;
                }
                let rate = f64::from(self.rate);
                let start_frames = (self.source.start * rate).round();
                let end_frames = (self.source.end * rate).round();
                let span_frames = end_frames - start_frames;
                let last_frame = (self.duration * rate).round();
                if span_frames <= 0. || span_frames >= last_frame {
                    return None;
                }
                let delta_frames = (dt_source * rate).round();
                let next_start = (start_frames + delta_frames).clamp(0., last_frame - span_frames);
                if next_start == start_frames {
                    return None;
                }
                let range = (next_start / rate)..((next_start + span_frames) / rate);
                let edit = AudioClipEdit::SetSourceRange {
                    start_seconds: range.start,
                    end_seconds: Some(range.end),
                };
                Some((
                    Preview {
                        source: range,
                        fade_in: self.fade_in,
                        fade_out: self.fade_out,
                    },
                    edit,
                ))
            }
            Handle::FadeIn => {
                if self.fade_duration <= 0. {
                    return None;
                }
                let fade_delta =
                    dt_source * self.output_per_source() * if self.reverse { -1. } else { 1. };
                let max_fade = (self.fade_duration - self.fade_out).max(0.);
                let next_fade = (self.fade_in + fade_delta).clamp(0., max_fade);
                if (next_fade - self.fade_in).abs() < 1e-6 {
                    return None;
                }
                Some((
                    Preview {
                        source: self.source.clone(),
                        fade_in: next_fade,
                        fade_out: self.fade_out,
                    },
                    AudioClipEdit::FadeIn { seconds: next_fade },
                ))
            }
            Handle::FadeOut => {
                if self.fade_duration <= 0. {
                    return None;
                }
                let fade_delta =
                    dt_source * self.output_per_source() * if self.reverse { -1. } else { 1. };
                let max_fade = (self.fade_duration - self.fade_in).max(0.);
                let next_fade = (self.fade_out - fade_delta).clamp(0., max_fade);
                if (next_fade - self.fade_out).abs() < 1e-6 {
                    return None;
                }
                Some((
                    Preview {
                        source: self.source.clone(),
                        fade_in: self.fade_in,
                        fade_out: next_fade,
                    },
                    AudioClipEdit::FadeOut { seconds: next_fade },
                ))
            }
        }
    }
}

pub(in crate::workbench::sound_object_editor) struct Gesture {
    plot: Plot,
    scope: Scope,
    handle: Handle,
    pressed_x: Pixels,
    preview: Preview,
    _activation: Subscription,
    _blur: Subscription,
}

impl Gesture {
    pub(super) fn preview<'a>(&'a self, track: &State, window: &Window) -> Option<&'a Preview> {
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

    fn press_waveform_handle(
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
        let slop = unit(7.).to_pixels(window.rem_size());
        let fade_height = unit(FADE_STRIP_HEIGHT)
            .to_pixels(window.rem_size())
            .min(plot.bounds.size.height);
        if let Some(scope) = self.track_scope(selection, presentation, window, cx)
            && let Some(state) = &mut self.track_clip
            && let Some(handle) = plot.handle_at(event.position, slop, fade_height)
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
                handle,
                plot: plot.clone(),
                pressed_x: event.position.x,
                preview: plot.initial_preview(),
                _activation: activation,
                _blur: blur,
            });
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn move_waveform_handle(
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
        let outcome = plot.apply(drag.handle, position.x - drag.pressed_x);
        if !release {
            let preview = outcome
                .map(|(preview, _)| preview)
                .unwrap_or_else(|| plot.initial_preview());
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
        if let Some((_, edit)) = outcome
            && let Some(state) = &self.track_clip
        {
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
    hitboxes: Vec<(Handle, Hitbox)>,
    window: &mut Window,
) {
    for (handle, hitbox) in &hitboxes {
        window.set_cursor_style(handle.cursor(), hitbox);
    }
    let down = entity.clone();
    let pressed = plot.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && hitboxes.iter().any(|(_, hitbox)| hitbox.is_hovered(window))
        {
            _ = down.update(cx, |editor, cx| {
                editor.press_waveform_handle(&selection, presentation, &pressed, event, window, cx);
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
                    editor.move_waveform_handle(&moving, event.position, false, window, cx);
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
                editor.move_waveform_handle(&plot, event.position, true, window, cx);
            });
        }
    });
}
