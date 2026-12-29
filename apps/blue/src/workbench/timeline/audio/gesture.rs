//! The waveform, drag handles and preview share the same displayed clip bounds.
use super::*;
use crate::workbench::timeline::selection::ScoreLayout;

#[derive(Clone, Copy)]
pub(in crate::workbench::timeline) enum Handle {
    Body,
    Left,
    Right,
    FadeIn,
    FadeOut,
}

pub(in crate::workbench::timeline) struct ClipGeometry {
    pub(in crate::workbench::timeline) bounds: (f64, f64),
    pub(in crate::workbench::timeline) width: Pixels,
    pub(in crate::workbench::timeline) rem: Pixels,
    pub(in crate::workbench::timeline) layer: LayerKey,
    pub(in crate::workbench::timeline) layout: ScoreLayout,
}

pub(in crate::workbench::timeline) struct ClipGesture {
    scope: StructureScope,
    host: AnyWindowHandle,
    space: DragSpace,
    viewport: Bounds<Pixels>,
    offset: Point<Pixels>,
    origin: Point<Pixels>,
    source_layer: LayerKey,
    track_rows: Vec<(LayerKey, Bounds<Pixels>)>,
    dragged: bool,
    additive: bool,
    editor_revision: u64,
    target: String,
    handle: Handle,
    bounds: (f64, f64),
    media: AudioClipMediaView,
    preview: Option<(AudioClipEdit, (f64, f64), AudioClipMediaView)>,
    _guard: DragGuard,
    _escape: Subscription,
}

impl ClipGesture {
    pub(in crate::workbench::timeline) fn axis(&self) -> Axis {
        self.space.axis
    }

    pub(in crate::workbench::timeline) fn host(&self) -> AnyWindowHandle {
        self.host
    }

    fn past_threshold(&self, pointer: Point<Pixels>) -> bool {
        let movement = pointer - self.origin;
        self.space.past_threshold(movement.x)
            || (matches!(self.handle, Handle::Body) && self.space.past_threshold(movement.y))
    }

    fn current(&self, view: &Timeline, window: &Window, cx: &App) -> bool {
        self.space.rem == window.rem_size()
            && self.viewport == view.scroll.bounds()
            && self.offset == view.scroll.offset()
            && view.track_copy_focus.is_focused(window)
            && view.project.read(cx).editor_revision() == self.editor_revision
            && view.structure_current(&self.scope, window, cx)
            && view.is_track_copy_target(&self.target, cx)
            && !view.inline_draft_blocked(cx)
            && view
                .owner
                .upgrade()
                .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
    }
}

impl Timeline {
    pub(in crate::workbench::timeline) fn audio_preview(
        &self,
        target: &str,
    ) -> Option<((f64, f64), &AudioClipMediaView)> {
        let gesture = self
            .audio_gesture
            .as_ref()
            .filter(|gesture| gesture.target == target)?;
        gesture
            .preview
            .as_ref()
            .map(|(_, bounds, media)| (*bounds, media))
    }

    pub(in crate::workbench::timeline) fn audio_preview_destination(&self) -> Option<(&str, &str)> {
        let gesture = self.audio_gesture.as_ref()?;
        match &gesture.preview.as_ref()?.0 {
            AudioClipEdit::MoveToTrack { layer, .. } => Some((&gesture.target, layer)),
            _ => None,
        }
    }

    pub(in crate::workbench::timeline) fn cancel_audio_gesture(&mut self, cx: &mut Context<Self>) {
        if self.audio_gesture.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::workbench::timeline) fn invalidate_audio_gesture(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .audio_gesture
            .as_ref()
            .is_some_and(|gesture| !gesture.current(self, window, cx))
        {
            self.cancel_audio_gesture(cx);
        }
    }

    pub(in crate::workbench::timeline) fn audio_clip_input(
        &self,
        element: Stateful<Div>,
        scope: &StructureScope,
        clip: &TimelineClip,
        geometry: ClipGeometry,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let ClipGeometry {
            bounds,
            width,
            rem,
            layer,
            layout,
        } = geometry;
        let target = clip.key.to_opaque_id();
        let press = move |handle| {
            let target = target.clone();
            let scope = scope.clone();
            let media = clip.media.clone();
            let source_layer = layer.clone();
            let layout = layout.clone();
            cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                view.cancel_placement(cx);
                if view.settle_timeline_draft_on_press(window, cx)
                    || !view.structure_current(&scope, window, cx)
                {
                    return;
                }
                let target = target.clone();
                let Some(owner) = view.owner.upgrade() else {
                    return;
                };
                if owner.read(cx).competing_project_draft(cx) {
                    return;
                }
                view.focus_track_copy(target.clone(), window, cx);
                let host = window.window_handle();
                let timeline = cx.weak_entity();
                let escape = cx.intercept_keystrokes(move |event, window, cx| {
                    if event.keystroke.key == "escape" && window.window_handle() == host {
                        let _ = timeline.update(cx, |view, cx| {
                            if view.audio_gesture.is_some() {
                                view.cancel_audio_gesture(cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                });
                view.audio_gesture = Some(ClipGesture {
                    scope: scope.clone(),
                    host,
                    space: DragSpace {
                        axis: scope.axis,
                        rem: window.rem_size(),
                    },
                    viewport: view.scroll.bounds(),
                    offset: view.scroll.offset(),
                    origin: event.position,
                    source_layer: source_layer.clone(),
                    track_rows: if matches!(handle, Handle::Body) {
                        layout
                            .rows()
                            .into_iter()
                            .filter(|row| row.track && row.eligible)
                            .map(|row| (row.layer, row.bounds))
                            .collect()
                    } else {
                        Vec::new()
                    },
                    dragged: false,
                    additive: event.modifiers.shift,
                    editor_revision: view.project.read(cx).editor_revision(),
                    target,
                    handle,
                    bounds,
                    media: media.clone(),
                    preview: None,
                    _guard: DragGuard::new(
                        &view.track_copy_focus,
                        window,
                        cx,
                        Self::cancel_audio_gesture,
                    ),
                    _escape: escape,
                });
            })
        };
        let element = element.on_mouse_down(MouseButton::Left, press(Handle::Body));
        if !self.is_track_copy_target(&clip.key.to_opaque_id(), cx) {
            return element;
        }
        let Some(clock) = self
            .project
            .read(cx)
            .transport()
            .and_then(|t| t.track_audio_clock())
        else {
            return element;
        };
        let media = self
            .audio_preview(&clip.key.to_opaque_id())
            .map_or(&clip.media, |(_, media)| media);
        let (start, duration) = bounds;
        let end = start + duration;
        let axis = scope.axis;
        let edge = (width / 4.).min(rem * crate::style::rem_value(6.));
        let handle = edge.min(rem * crate::style::rem_value(5.));
        let width_from_start = |beat| (rem * (axis.x(beat) - axis.x(start))).clamp(px(0.), width);
        let fade_in = clock.seconds_to_beats(clock.beats_to_seconds(start) + media.fade_in_seconds);
        let fade_out = clock.seconds_to_beats(clock.beats_to_seconds(end) - media.fade_out_seconds);
        element
            .child(
                div()
                    .id("trim-left")
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(edge)
                    .cursor_ew_resize()
                    .on_mouse_down(MouseButton::Left, press(Handle::Left)),
            )
            .child(
                div()
                    .id("trim-right")
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(edge)
                    .cursor_ew_resize()
                    .on_mouse_down(MouseButton::Left, press(Handle::Right)),
            )
            .when(width >= rem * crate::style::rem_value(24.), |element| {
                let left =
                    (width_from_start(fade_in) - handle / 2.).clamp(edge, width - edge - handle);
                let right =
                    (width_from_start(fade_out) - handle / 2.).clamp(edge, width - edge - handle);
                let overlap = (right - left).abs() < handle;
                element
                    .child(
                        div()
                            .id("fade-in")
                            .absolute()
                            .left(left - px(1.))
                            .top_0()
                            .w(handle + px(2.))
                            .h(handle + px(2.))
                            .bg(rgb(palette::EMPHASIS))
                            .border_1()
                            .border_color(rgb(palette::AUDIO_HANDLE_EDGE))
                            .cursor_ew_resize()
                            .on_mouse_down(MouseButton::Left, press(Handle::FadeIn)),
                    )
                    .child(
                        div()
                            .id("fade-out")
                            .absolute()
                            .left(right - px(1.))
                            .when(!overlap, |handle| handle.top_0())
                            .when(overlap, |handle| handle.bottom_0())
                            .w(handle + px(2.))
                            .h(handle + px(2.))
                            .bg(rgb(palette::EMPHASIS))
                            .border_1()
                            .border_color(rgb(palette::AUDIO_HANDLE_EDGE))
                            .cursor_ew_resize()
                            .on_mouse_down(MouseButton::Left, press(Handle::FadeOut)),
                    )
            })
    }

    fn update_audio_gesture(
        &mut self,
        pointer: Point<Pixels>,
        shift: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_audio_gesture(window, cx);
        let Some(gesture) = &self.audio_gesture else {
            return;
        };
        let previous = gesture.preview.is_some();
        let dragged = gesture.past_threshold(pointer);
        let preview = self.audio_candidate(gesture, pointer, shift, window, cx);
        let gesture = self.audio_gesture.as_mut().unwrap();
        gesture.dragged |= dragged;
        if previous || preview.is_some() {
            gesture.preview = preview;
            cx.notify();
        }
    }

    fn audio_candidate(
        &self,
        gesture: &ClipGesture,
        pointer: Point<Pixels>,
        shift: bool,
        window: &Window,
        cx: &App,
    ) -> Option<(AudioClipEdit, (f64, f64), AudioClipMediaView)> {
        if !gesture.past_threshold(pointer) {
            return None;
        }
        let project = self.project.read(cx);
        if project.multi_selection_with_clips()
            && project.score_selection().contains(&gesture.target)
        {
            return None;
        }
        let clock = project.transport()?;
        let axis = gesture.space.axis;
        let delta = self.pointer_beat(axis, pointer.x, window)
            - self.pointer_beat(axis, gesture.origin.x, window);
        let snap = |beat: f64| {
            if shift {
                beat.max(0.)
            } else {
                clock.snap_beat_at_scale(beat, axis.pixels_per_beat())
            }
        };
        let (start, duration) = gesture.bounds;
        let end = start + duration;
        let clock = clock.track_audio_clock()?;
        let seconds = |beat| clock.beats_to_seconds(beat);
        let output = seconds(end) - seconds(start);
        let edit = match gesture.handle {
            Handle::Body => {
                if !gesture.viewport.contains(&pointer) {
                    return None;
                }
                let (layer, _) = gesture
                    .track_rows
                    .iter()
                    .find(|(_, row)| row.contains(&pointer))?;
                let start_beat = if delta == 0. {
                    start
                } else {
                    snap(start + delta)
                };
                if *layer == gesture.source_layer {
                    AudioClipEdit::Move { start_beat }
                } else {
                    AudioClipEdit::MoveToTrack {
                        layer: layer.to_opaque_id(),
                        start_beat,
                    }
                }
            }
            Handle::Left => AudioClipEdit::TrimLeft {
                start_beat: snap(start + delta),
            },
            Handle::Right => AudioClipEdit::TrimRight {
                end_beat: snap(end + delta),
            },
            Handle::FadeIn => {
                let edge = clock.seconds_to_beats(seconds(start) + gesture.media.fade_in_seconds);
                AudioClipEdit::FadeIn {
                    seconds: (seconds((edge + delta).clamp(start, end)) - seconds(start))
                        .clamp(0., (output - gesture.media.fade_out_seconds).max(0.)),
                }
            }
            Handle::FadeOut => {
                let edge = clock.seconds_to_beats(seconds(end) - gesture.media.fade_out_seconds);
                AudioClipEdit::FadeOut {
                    seconds: (seconds(end) - seconds((edge + delta).clamp(start, end)))
                        .clamp(0., (output - gesture.media.fade_in_seconds).max(0.)),
                }
            }
        };
        let (bounds, media) = project
            .history()?
            .document()
            .preview_audio_clip(&gesture.target, &edit)
            .ok()?;
        Some((edit, bounds, media))
    }

    fn release_audio_gesture(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_audio_gesture(window, cx);
        let Some(gesture) = self.audio_gesture.take() else {
            return;
        };
        cx.notify();
        if !gesture.viewport.contains(&event.position) {
            return;
        }
        if matches!(gesture.handle, Handle::Body)
            && !gesture.dragged
            && !gesture.past_threshold(event.position)
        {
            if gesture.additive {
                let selected = selection::toggle(self.additive_selection(cx), gesture.target);
                // The gesture's copy focus may disappear with this toggle.
                window.focus(&self.surface_focus(), cx);
                cx.emit(SelectScores(selected));
            } else {
                cx.emit(InspectTrackClip(gesture.target));
            }
            return;
        }
        let Some((edit, _, _)) =
            self.audio_candidate(&gesture, event.position, event.modifiers.shift, window, cx)
        else {
            return;
        };
        if let Some(history) = self.project.read(cx).history() {
            cx.emit(ProjectOperation::AudioClip(
                history
                    .document()
                    .audio_clip_patch(gesture.target.clone(), edit),
            ));
            cx.emit(InspectTrackClip(gesture.target));
        }
    }

    pub(in crate::workbench::timeline) fn audio_pointer_events(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let timeline = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let weak = timeline.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && weak
                            .upgrade()
                            .is_some_and(|view| view.read(cx).audio_gesture.is_some())
                    {
                        let _ = weak.update(cx, |view, cx| {
                            if event.dragging() {
                                view.update_audio_gesture(
                                    event.position,
                                    event.modifiers.shift,
                                    window,
                                    cx,
                                );
                            } else {
                                view.cancel_audio_gesture(cx);
                            }
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = weak.update(cx, |view, cx| {
                            if view.audio_gesture.is_some() {
                                view.release_audio_gesture(event, window, cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = weak.update(cx, |view, cx| view.cancel_audio_gesture(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }
}
