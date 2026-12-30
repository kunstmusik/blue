//! A viewport projects the waveform, passage and ruler in source seconds.
mod cursor;
mod edges;
use super::{Selection, SoundObjectEditor, State, WaveformPreview};
use crate::style::BlueButton;
use crate::style::{palette, unit};
use blue_data::project::TrackClipDetails;
use blue_host::AudioWaveform;
pub(super) use edges::Gesture;
use gpui_kit::{
    base::Selectable,
    component::{Disableable, Sizable, Size as ButtonSize, button::Button},
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, ops::Range, rc::Rc, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Viewport {
    zoom: f64,
    start: f64,
    nominal_duration: Option<f64>,
    ruler: Ruler,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.,
            start: 0.,
            nominal_duration: None,
            ruler: Ruler::Seconds,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ruler {
    Seconds,
    Beats,
}

#[derive(Clone, Copy)]
enum ViewEdit {
    Zoom { factor: f64, anchor: f64 },
    Pan(f64),
    Reset,
    Ruler(Ruler),
}

impl Viewport {
    pub(super) fn for_clip(clip: &TrackClipDetails) -> Self {
        Self {
            nominal_duration: clip
                .recording_duration_seconds
                .filter(|value| value.is_finite() && *value > 0.)
                .or_else(|| {
                    clip.media
                        .source_end_seconds
                        .filter(|value| value.is_finite() && *value > 0.)
                }),
            ruler: if clip.media.synchronized && calibration(clip).is_some() {
                Ruler::Beats
            } else {
                Ruler::Seconds
            },
            ..Self::default()
        }
    }

    fn range(self, duration: f64) -> Range<f64> {
        if duration <= 0. {
            return 0. ..0.;
        }
        let base = self.nominal_duration.unwrap_or(duration).min(duration);
        let span = if self.zoom <= base / duration {
            duration
        } else {
            base / self.zoom
        };
        let start = self.start.clamp(0., duration - span);
        start..(start + span).min(duration)
    }

    fn apply(&mut self, edit: ViewEdit, duration: f64) {
        let before = self.range(duration);
        let span = before.end - before.start;
        match edit {
            ViewEdit::Reset => {
                self.zoom = 1.;
                self.start = 0.;
            }
            ViewEdit::Ruler(ruler) => self.ruler = ruler,
            ViewEdit::Pan(amount) => self.start = before.start + amount * span,
            ViewEdit::Zoom { factor, anchor } => {
                let anchor = anchor.clamp(0., 1.);
                let base = self.nominal_duration.unwrap_or(duration).min(duration);
                let minimum = base / duration;
                let next = (self.zoom.max(minimum) * factor).clamp(minimum, 32.);
                self.zoom = next;
                self.start = before.start + anchor * (span - (base / next).min(duration));
            }
        }
        self.start = self.range(duration).start;
    }

    pub(super) fn retain_view(&mut self, previous: Self) {
        self.zoom = previous.zoom;
        self.ruler = previous.ruler;
        self.start = previous.start;
    }
}

impl SoundObjectEditor {
    fn change_track_view(
        &mut self,
        selection: &Selection,
        presentation: u64,
        edit: ViewEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .track_scope(selection, presentation, window, cx)
            .is_none()
        {
            return false;
        }
        let Some(state) = &mut self.track_clip else {
            return false;
        };
        let Some(WaveformPreview::Ready(waveform)) = &state.waveform else {
            return false;
        };
        if matches!(edit, ViewEdit::Ruler(Ruler::Beats)) && calibration(&state.clip).is_none() {
            return false;
        }
        let before = state.viewport;
        state.viewport.apply(edit, waveform.duration_seconds);
        if before != state.viewport {
            state.range_drag = None;
            cx.notify();
        }
        true
    }

    pub(super) fn track_zoom_controls(&self, state: &State, cx: &Context<Self>) -> Div {
        let selection = &state.selection;
        let presentation = self.presentation;
        let button = |id: &'static str,
                      icon: Option<gpui_kit::assets::IconName>,
                      accessible: &'static str,
                      edit,
                      disabled| {
            let selection = selection.clone();
            let button = Button::new(id)
                .debug_selector(move || id.into())
                .with_size(ButtonSize::Small)
                .outline();
            match icon {
                Some(icon) => button.child(crate::style::action_icon(icon)),
                None if state.viewport.zoom < 0.01 => button.blue_label("<1%"),
                None => button.blue_label(format!("{:.0}%", state.viewport.zoom * 100.)),
            }
            .accessibility_label(accessible)
            .disabled(disabled)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.change_track_view(&selection, presentation, edit, window, cx);
            }))
        };
        let zoom = state.viewport.zoom;
        let duration = match &state.waveform {
            Some(WaveformPreview::Ready(waveform)) => waveform.duration_seconds,
            _ => 0.,
        };
        let fully_zoomed_out =
            state.viewport.range(duration).end - state.viewport.range(duration).start >= duration;
        let beat_ruler = state.viewport.ruler == Ruler::Beats && calibration(&state.clip).is_some();
        let ruler_button = |id: &'static str,
                            label: &'static str,
                            accessible: &'static str,
                            mode: Ruler,
                            selected: bool,
                            disabled: bool| {
            let selection = selection.clone();
            Button::new(id)
                .debug_selector(move || id.into())
                .with_size(ButtonSize::Small)
                .outline()
                .blue_label(label)
                .selected(selected)
                .accessibility_label(accessible)
                .disabled(disabled)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.change_track_view(
                        &selection,
                        presentation,
                        ViewEdit::Ruler(mode),
                        window,
                        cx,
                    );
                }))
        };
        div()
            .flex()
            .gap(unit(2.))
            .child(button(
                "track-wave-zoom-out",
                Some(gpui_kit::assets::IconName::Minus),
                "Zoom out waveform",
                ViewEdit::Zoom {
                    factor: 1. / 1.5,
                    anchor: 0.,
                },
                fully_zoomed_out,
            ))
            .child(button(
                "track-wave-zoom-reset",
                None,
                "Reset waveform zoom",
                ViewEdit::Reset,
                zoom == 1. && state.viewport.start == 0.,
            ))
            .child(button(
                "track-wave-zoom-in",
                Some(gpui_kit::assets::IconName::Plus),
                "Zoom in waveform",
                ViewEdit::Zoom {
                    factor: 1.5,
                    anchor: 0.,
                },
                zoom >= 32.,
            ))
            .child(ruler_button(
                "track-wave-ruler-seconds",
                "Sec",
                "Waveform ruler in seconds",
                Ruler::Seconds,
                !beat_ruler,
                false,
            ))
            .child(ruler_button(
                "track-wave-ruler-beats",
                "Beats",
                "Waveform ruler in source beats",
                Ruler::Beats,
                beat_ruler,
                calibration(&state.clip).is_none(),
            ))
    }
}

pub(super) fn view(
    source: Arc<AudioWaveform>,
    state: &State,
    presentation: u64,
    can_edit: bool,
    cx: &Context<SoundObjectEditor>,
) -> Div {
    let duration = source.duration_seconds;
    let viewport = state.viewport.range(duration);
    let span = viewport.end - viewport.start;
    let ranges = passage(&state.clip, duration);
    // A shorter replacement can clip the painted selection, but its edge
    // must never become an authored endpoint through a drag or keystroke.
    let source_end = state.source_end().unwrap_or(duration).min(duration);
    let editable = can_edit && state.clip.media.source_end_seconds == Some(source_end) && span > 0.;
    let endpoints = state.clip.media.source_start_seconds..source_end;
    let fade_in = state.clip.media.fade_in_seconds;
    let fade_out = state.clip.media.fade_out_seconds;
    let fade_duration = fade_duration(&state.clip, source_end);
    let reverse = state.clip.media.reverse;
    let synchronized = state.clip.media.synchronized;
    let selection_for_edges = state.selection.clone();
    let owner = cx.weak_entity();
    let ticks = ruler_ticks(
        &state.clip,
        state.viewport.ruler,
        &viewport,
        duration,
        state.plot_width,
    );
    let measured_selection = state.selection.clone();
    let measured_owner = cx.weak_entity();
    let previous_width = state.plot_width;
    let ruler = div()
        .relative()
        .h(unit(21.))
        .flex_none()
        .overflow_hidden()
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::PANEL_HEADER))
        .text_color(rgb(palette::MUTED))
        .children(
            ticks
                .into_iter()
                .enumerate()
                .map(|(index, (second, label))| {
                    div()
                        .debug_selector({
                            let label = label.clone();
                            move || format!("track-wave-tick-{index}-{label}")
                        })
                        .absolute()
                        .left(relative(((second - viewport.start) / span) as f32))
                        .top_0()
                        .h_full()
                        .px(unit(4.))
                        .border_l_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .child(label)
                }),
        );
    let sampled = source.sampled;
    let selection = state.selection.clone();
    let geometry = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let measured = geometry.clone();
    let visible = viewport.clone();
    let edge_view = visible.clone();
    let rate = source.sample_rate;
    let target = cursor::Target::new(state, presentation, source.clone());
    let cursor_bar = target.bar(state, can_edit, cx);
    let pointer = target.clone();
    let pointer_bounds = geometry.clone();
    let cursor_focus = state.wave_focus.clone();
    let cursor_second = state
        .cursor_frame
        .map(|frame| frame as f64 / f64::from(rate));
    let key_targets = edges::key_targets(
        state,
        presentation,
        editable && rate > 0 && endpoints.start < endpoints.end,
        &viewport,
        &endpoints,
        cx,
    );
    let pan = |id: &'static str,
               label: &'static str,
               title: &'static str,
               amount: f64,
               disabled: bool| {
        let selection = state.selection.clone();
        Button::new(id)
            .debug_selector(move || id.into())
            .with_size(ButtonSize::Small)
            .outline()
            .blue_label(label)
            .accessibility_label(title)
            .disabled(disabled)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.change_track_view(&selection, presentation, ViewEdit::Pan(amount), window, cx);
            }))
    };
    div()
        .debug_selector(|| "track-clip-waveform".into())
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(ruler)
        .child(
            div()
                .id("track-wave-source")
                .debug_selector(|| "track-wave-source".into())
                .track_focus(&state.wave_focus)
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .bg(rgb(palette::FIELD_BACKGROUND))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                        if let Some(bounds) = pointer_bounds.get() {
                            pointer.press(editor, event.position, bounds, window, cx);
                        }
                    }),
                )
                .on_key_down(
                    cx.listener(move |editor, event: &KeyDownEvent, window, cx| {
                        target.key(editor, event, window, cx);
                    }),
                )
                .on_scroll(cx.listener(move |view, e: &ScrollEvent, window, cx| {
                    let Some(bounds) = geometry.get().filter(|bounds| bounds.size.width > px(0.))
                    else {
                        return;
                    };
                    let delta = e.delta.pixel_delta(unit(16.).to_pixels(window.rem_size()));
                    let edit = if (e.control || e.platform) && delta.y != px(0.) {
                        ViewEdit::Zoom {
                            factor: if delta.y > px(0.) { 1.25 } else { 0.8 },
                            anchor: f64::from((e.position.x - bounds.left()) / bounds.size.width),
                        }
                    } else if span < duration && (delta.x != px(0.) || e.shift) {
                        let movement = if delta.x != px(0.) { delta.x } else { delta.y };
                        ViewEdit::Pan(-f64::from(movement / bounds.size.width))
                    } else {
                        return;
                    };
                    if view.change_track_view(&selection, presentation, edit, window, cx) {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }))
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            let width = ((bounds.size.width / window.rem_size()) * 16.).floor();
                            if width > 0. && width != previous_width {
                                let owner = measured_owner.clone();
                                let selection = measured_selection.clone();
                                cx.defer(move |cx| {
                                    let _ = owner.update(cx, |editor, cx| {
                                        if editor.presentation == presentation
                                            && let Some(state) = editor.track_clip.as_mut()
                                            && state.selection == selection
                                            && state.plot_width != width
                                        {
                                            state.plot_width = width;
                                            cx.notify();
                                        }
                                    });
                                });
                            }
                            (editable && endpoints.start < endpoints.end).then(|| {
                                let plot = edges::Plot {
                                    bounds,
                                    visible: edge_view.clone(),
                                    source: endpoints.clone(),
                                    duration,
                                    rate,
                                    fade_in,
                                    fade_out,
                                    fade_duration,
                                    reverse,
                                };
                                let hitboxes = plot.hitboxes(window);
                                (plot, hitboxes)
                            })
                        },
                        move |bounds, handles, window, cx| {
                            measured.set(Some(bounds));
                            let active_preview = owner.upgrade().and_then(|editor| {
                                let track = editor.read(cx).track_clip.as_ref()?;
                                track.range_drag.as_ref()?.preview(track, window).cloned()
                            });
                            let active_ranges = active_preview
                                .as_ref()
                                .map(|preview| [Some(preview.source.clone()), None]);
                            let active_fades = if let Some(preview) = &active_preview {
                                (preview.fade_in, preview.fade_out)
                            } else {
                                (fade_in, fade_out)
                            };
                            paint(
                                bounds,
                                &source,
                                &visible,
                                active_ranges.as_ref().unwrap_or(&ranges),
                                handles.is_some(),
                                FadeOverlay {
                                    fade_in: active_fades.0,
                                    fade_out: active_fades.1,
                                    fade_duration,
                                    reverse,
                                    synchronized,
                                },
                                window,
                            );
                            if let Some(second) = cursor_second {
                                cursor::paint(second, bounds, &visible, window);
                            }
                            if cursor_focus.is_focused(window) {
                                window.paint_quad(outline(
                                    bounds,
                                    rgb(palette::FOCUS),
                                    BorderStyle::Solid,
                                ));
                            }
                            if let Some((plot, hitboxes)) = handles {
                                edges::input(
                                    owner.clone(),
                                    selection_for_edges,
                                    source.clone(),
                                    presentation,
                                    plot,
                                    hitboxes,
                                    window,
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .children(key_targets)
                .when(sampled, |plot| {
                    plot.child(
                        div()
                            .absolute()
                            .top(unit(4.))
                            .right(unit(6.))
                            .px(unit(5.))
                            .bg(rgb(palette::PANEL_HEADER))
                            .text_color(rgb(palette::MUTED))
                            .child("Sampled waveform"),
                    )
                }),
        )
        .child(cursor_bar)
        .when(state.viewport.zoom != 1. && span < duration, |editor| {
            editor.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .px(unit(4.))
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(pan(
                        "track-wave-pan-left",
                        "‹",
                        "Pan waveform left",
                        -0.5,
                        viewport.start == 0.,
                    ))
                    .child(
                        div()
                            .debug_selector(|| "track-wave-visible-range".into())
                            .text_color(rgb(palette::MUTED))
                            .child(format!("{:.2}–{:.2} s", viewport.start, viewport.end)),
                    )
                    .child(pan(
                        "track-wave-pan-right",
                        "›",
                        "Pan waveform right",
                        0.5,
                        viewport.end == duration,
                    )),
            )
        })
}

fn calibration(clip: &TrackClipDetails) -> Option<f64> {
    clip.media
        .source_bpm
        .filter(|bpm| bpm.is_finite() && *bpm > 0.)
}

fn ruler_ticks(
    clip: &TrackClipDetails,
    ruler: Ruler,
    viewport: &Range<f64>,
    duration: f64,
    width: f32,
) -> Vec<(f64, String)> {
    let span = viewport.end - viewport.start;
    let width = if width > 0. { f64::from(width) } else { 432. };
    if let Ruler::Beats = ruler
        && let Some(bpm) = calibration(clip)
    {
        let seconds_per_beat = 60. / bpm;
        let source_start = clip.media.source_start_seconds;
        let source_end = clip
            .media
            .source_end_seconds
            .unwrap_or(duration)
            .min(duration);
        let stride = ((48. * span / (width * seconds_per_beat)).log2().ceil())
            .max(0.)
            .exp2();
        let first =
            (((viewport.start - source_start) / seconds_per_beat).max(0.) / stride).ceil() * stride;
        let last = (viewport.end.min(source_end) - source_start) / seconds_per_beat;
        if !stride.is_finite() || last >= (1_u64 << 53) as f64 {
            return Vec::new();
        }
        return (0..512)
            .map(|index| first + index as f64 * stride)
            .take_while(|beat| *beat <= last + 1e-9)
            .map(|beat| {
                (
                    source_start + beat * seconds_per_beat,
                    format!("{:.0}", beat + 1.),
                )
            })
            .collect();
    }
    let step = ruler_step(span, width);
    let precision = if step < 1. {
        (-step.log10().floor()).clamp(2., 6.) as usize
    } else {
        1
    };
    let first = (viewport.start / step).ceil() * step;
    (0..512)
        .map(|index| first + index as f64 * step)
        .take_while(|second| *second < viewport.end)
        .map(|second| (second, format!("{second:.precision$}s")))
        .collect()
}

fn ruler_step(duration: f64, width: f64) -> f64 {
    let target = (width / 72.).floor().max(2.);
    let desired = duration / target;
    let power = 10_f64.powf(desired.max(1e-6).log10().floor());
    let norm = desired / power;
    let factor = if norm < 1.5 {
        1.
    } else if norm < 3.5 {
        2.
    } else if norm < 7.5 {
        5.
    } else {
        10.
    };
    factor * power
}

fn passage(clip: &TrackClipDetails, duration: f64) -> [Option<Range<f64>>; 2] {
    // An excerpt's authored range is shown even when playback ends early.
    if let Some(end) = clip.media.source_end_seconds {
        let start = clip.media.source_start_seconds.clamp(0., duration);
        let end = end.clamp(0., duration);
        return [(end > start).then_some(start..end), None];
    }
    clip.media.source_ranges(
        0. ..1.,
        0. ..clip.elapsed_seconds.unwrap_or_default(),
        duration,
    )
}

#[derive(Clone, Copy)]
struct FadeOverlay {
    fade_in: f64,
    fade_out: f64,
    fade_duration: f64,
    reverse: bool,
    synchronized: bool,
}

fn fade_duration(clip: &TrackClipDetails, source_end: f64) -> f64 {
    if clip.media.synchronized {
        clip.elapsed_seconds
            .filter(|value| value.is_finite() && *value > 0.)
            .unwrap_or(0.)
    } else {
        (source_end - clip.media.source_start_seconds).max(0.)
    }
}

fn paint(
    bounds: Bounds<Pixels>,
    source: &AudioWaveform,
    viewport: &Range<f64>,
    ranges: &[Option<Range<f64>>; 2],
    handles_visible: bool,
    fades: FadeOverlay,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) || source.channels.is_empty() {
        return;
    }
    let span = viewport.end - viewport.start;
    let x = |second: f64| {
        bounds.left() + bounds.size.width * ((second - viewport.start) / span).clamp(0., 1.) as f32
    };
    for range in ranges.iter().flatten() {
        let start = range.start.max(viewport.start);
        let end = range.end.min(viewport.end);
        if start >= end {
            continue;
        }
        window.paint_quad(fill(
            Bounds::new(
                point(x(start), bounds.top()),
                size(x(end) - x(start), bounds.size.height),
            ),
            rgba(palette::PROPERTY_SELECTED),
        ));
    }

    let height = bounds.size.height / source.channels.len() as f32;
    for (channel, peaks) in source.channels.iter().enumerate() {
        let top = bounds.top() + height * channel as f32;
        let center = top + height / 2.;
        for y in [top, center] {
            window.paint_quad(fill(
                Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.))),
                rgba(palette::PIANO_GRID),
            ));
        }
        let visible = visible_peaks(
            peaks,
            source.duration_seconds,
            viewport,
            (f32::from(bounds.size.width) * window.scale_factor().round().clamp(1., 2.)).ceil()
                as usize,
        );
        if let Some(&(first_time, _, first)) = visible.first() {
            let position =
                |second: f64, sample: f32| point(x(second), center - height * 0.4 * sample);
            let envelope = |path: &mut PathBuilder| {
                path.move_to(position(first_time, first));
                for &(second, _, high) in visible.iter().skip(1) {
                    path.line_to(position(second, high));
                }
                for &(second, low, _) in visible.iter().rev() {
                    path.line_to(position(second, low));
                }
                path.close();
            };
            let mut shape = PathBuilder::fill();
            envelope(&mut shape);
            if let Ok(path) = shape.build() {
                window.paint_path(path, rgb(palette::FOREGROUND).opacity(0.34));
            }
            let mut outline = PathBuilder::stroke(px(1.));
            envelope(&mut outline);
            if let Ok(path) = outline.build() {
                window.paint_path(path, rgb(palette::FOREGROUND).opacity(0.92));
            }
        }
    }

    if let [Some(range), None] = ranges {
        // Dim the source outside the passage, including the waveform itself.
        for (left, right) in [
            (bounds.left(), x(range.start)),
            (x(range.end), bounds.right()),
        ] {
            if right > left {
                window.paint_quad(fill(
                    Bounds::new(
                        point(left, bounds.top()),
                        size(right - left, bounds.size.height),
                    ),
                    black().opacity(0.45),
                ));
            }
        }
    }

    for range in ranges.iter().flatten() {
        for second in [range.start, range.end] {
            if second < viewport.start || second > viewport.end {
                continue;
            }
            let edge = x(second).min(bounds.right() - px(1.));
            window.paint_quad(fill(
                Bounds::new(point(edge, bounds.top()), size(px(1.5), bounds.size.height)),
                rgb(palette::PRIMARY),
            ));
            if !handles_visible {
                continue;
            }
            let cap_width = unit(10.)
                .to_pixels(window.rem_size())
                .min(bounds.size.width);
            let cap_height = unit(14.)
                .to_pixels(window.rem_size())
                .min(bounds.size.height);
            let cap_left = (edge - cap_width / 2.)
                .max(bounds.left())
                .min(bounds.right() - cap_width);
            let cap_top = (bounds.top()
                + unit(edges::FADE_STRIP_HEIGHT).to_pixels(window.rem_size()))
            .min((bounds.bottom() - cap_height).max(bounds.top()));
            window.paint_quad(quad(
                Bounds::new(point(cap_left, cap_top), size(cap_width, cap_height)),
                unit(4.).to_pixels(window.rem_size()),
                rgb(palette::BACKGROUND),
                px(1.),
                rgb(palette::PRIMARY).opacity(0.8),
                BorderStyle::Solid,
            ));
        }
    }

    let raw_x =
        |second: f64| bounds.left() + bounds.size.width * ((second - viewport.start) / span) as f32;
    let fade_duration = if fades.synchronized {
        fades.fade_duration
    } else if let [Some(range), None] = ranges {
        (range.end - range.start).max(0.)
    } else {
        fades.fade_duration
    };
    if let [Some(range), None] = ranges
        && fade_duration > 0.
        && range.end > range.start
    {
        let ratio = fade_duration / (range.end - range.start);
        let top = bounds.top();
        let bottom = bounds.bottom();
        let fade_strip = unit(edges::FADE_STRIP_HEIGHT)
            .to_pixels(window.rem_size())
            .min(bounds.size.height);
        let in_delta = fades.fade_in / ratio;
        let out_delta = fades.fade_out / ratio;
        let (in_anchor, in_corner, out_anchor, out_corner) = if fades.reverse {
            (
                range.end,
                (range.end - in_delta).clamp(range.start, range.end),
                range.start,
                (range.start + out_delta).clamp(range.start, range.end),
            )
        } else {
            (
                range.start,
                (range.start + in_delta).clamp(range.start, range.end),
                range.end,
                (range.end - out_delta).clamp(range.start, range.end),
            )
        };
        for (anchor, corner) in [(in_anchor, in_corner), (out_anchor, out_corner)] {
            if (corner - anchor).abs() > 1e-9
                && anchor.max(corner) > viewport.start
                && anchor.min(corner) < viewport.end
            {
                let mut wedge = PathBuilder::fill();
                wedge.move_to(point(raw_x(anchor), top));
                wedge.line_to(point(raw_x(corner), top));
                wedge.line_to(point(raw_x(anchor), bottom));
                wedge.close();
                if let Ok(path) = wedge.build() {
                    window.paint_path(path, black().opacity(0.32));
                }
                let mut curve = PathBuilder::stroke(px(1.5));
                curve.move_to(point(raw_x(anchor), bottom));
                curve.line_to(point(raw_x(corner), top));
                if let Ok(path) = curve.build() {
                    window.paint_path(path, rgb(palette::FOREGROUND).opacity(0.85));
                }
            }
            if handles_visible && corner >= viewport.start && corner <= viewport.end {
                let knob = unit(8.)
                    .to_pixels(window.rem_size())
                    .min(bounds.size.width)
                    .min(fade_strip);
                let cx_pos = x(corner).min(bounds.right() - px(1.));
                let left = (cx_pos - knob / 2.)
                    .max(bounds.left())
                    .min(bounds.right() - knob);
                let knob_top = top + (fade_strip - knob).max(px(0.)) / 2.;
                window.paint_quad(quad(
                    Bounds::new(point(left, knob_top), size(knob, knob)),
                    unit(2.).to_pixels(window.rem_size()),
                    rgb(palette::PRIMARY),
                    px(1.),
                    rgb(palette::FOREGROUND).opacity(0.9),
                    BorderStyle::Solid,
                ));
            }
        }
    }
}

// Merge every source bin intersecting a screen column; preserve narrow transients
// while bounding generated path vertices to the visible width.
fn visible_peaks(
    peaks: &[(f32, f32)],
    duration: f64,
    viewport: &Range<f64>,
    width: usize,
) -> Vec<(f64, f32, f32)> {
    if peaks.is_empty() || duration <= 0. || viewport.end <= viewport.start || width == 0 {
        return Vec::new();
    }
    let columns = width.min(8192);
    let span = viewport.end - viewport.start;
    let mut result = Vec::with_capacity(columns);
    for column in 0..columns {
        let start = viewport.start + span * column as f64 / columns as f64;
        let end = viewport.start + span * (column + 1) as f64 / columns as f64;
        let first = (start / duration * peaks.len() as f64).floor().max(0.) as usize;
        let last = (end / duration * peaks.len() as f64).ceil().max(0.) as usize;
        if let Some(slice) = peaks.get(first.min(peaks.len())..last.min(peaks.len()))
            && let Some(&(mut low, mut high)) = slice.first()
        {
            for &(next_low, next_high) in &slice[1..] {
                low = low.min(next_low);
                high = high.max(next_high);
            }
            result.push(((start + end) / 2., low, high));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{ViewEdit, Viewport, passage, visible_peaks};
    use blue_data::{
        project::{AudioClipMediaView, AudioClipSpeedMode, TrackClipDetails},
        time::TimeValue,
    };

    #[test]
    fn viewport_keeps_zoom_anchor_and_clamps_pan_and_reset() {
        let mut view = Viewport::default();
        view.apply(
            ViewEdit::Zoom {
                factor: 4.,
                anchor: 0.75,
            },
            20.,
        );
        assert_eq!(view.range(20.), 11.25..16.25);
        view.apply(ViewEdit::Pan(100.), 20.);
        assert_eq!(view.range(20.), 15. ..20.);
        view.apply(ViewEdit::Pan(-100.), 20.);
        assert_eq!(view.range(20.), 0. ..5.);
        view.apply(
            ViewEdit::Zoom {
                factor: 100.,
                anchor: 1.,
            },
            20.,
        );
        assert_eq!(view.zoom, 32.);
        assert_eq!(view.range(20.).end, 5.);
        view.apply(ViewEdit::Reset, 20.);
        assert_eq!(view.range(20.), 0. ..20.);
    }

    #[test]
    fn nominal_excerpt_can_zoom_out_to_full_observed_recording() {
        let mut view = Viewport {
            nominal_duration: Some(0.625),
            ..Viewport::default()
        };
        assert_eq!(view.range(5.), 0. ..0.625);
        view.apply(
            ViewEdit::Zoom {
                factor: 0.01,
                anchor: 0.,
            },
            5.,
        );
        assert_eq!(view.range(5.), 0. ..5.);
        view.apply(ViewEdit::Reset, 5.);
        assert_eq!(view.range(5.), 0. ..0.625);
    }

    #[test]
    fn tiny_excerpt_zoom_remains_reversible_and_uses_latest_nominal_extent() {
        let mut view = Viewport {
            nominal_duration: Some(0.001),
            ..Viewport::default()
        };
        for _ in 0..32 {
            view.apply(
                ViewEdit::Zoom {
                    factor: 1. / 1.5,
                    anchor: 0.,
                },
                10.,
            );
        }
        assert_eq!(view.range(10.), 0. ..10.);
        view.apply(
            ViewEdit::Zoom {
                factor: 1.5,
                anchor: 0.,
            },
            10.,
        );
        assert!(view.range(10.).end < 10.);
        let mut changed = Viewport {
            nominal_duration: Some(0.002),
            ..Viewport::default()
        };
        changed.retain_view(view);
        changed.apply(ViewEdit::Reset, 10.);
        assert_eq!(changed.range(10.), 0. ..0.002);
        view.retain_view(changed);
        view.apply(ViewEdit::Reset, 10.);
        assert_eq!(view.range(10.), 0. ..0.001);
    }

    #[test]
    fn visible_columns_retain_transients_and_bound_paint_work() {
        let mut peaks = vec![(0., 0.); 1000];
        peaks[510] = (-0.8, 0.9);
        let visible = visible_peaks(&peaks, 10., &(5. ..6.), 10);
        assert_eq!(visible.len(), 10);
        assert!(
            visible
                .iter()
                .any(|&(_, low, high)| low == -0.8 && high == 0.9)
        );
        assert!(visible_peaks(&peaks, 10., &(5. ..6.), 0).is_empty());
    }

    #[test]
    fn shows_explicit_excerpt_and_maps_legacy_wrapping_into_source_space() {
        let mut clip = TrackClipDetails {
            start: TimeValue::Beats(0.),
            duration: TimeValue::Seconds(2.),
            elapsed_seconds: Some(2.),
            recording_duration_seconds: Some(5.),
            media: AudioClipMediaView {
                path: "source.wav".into(),
                source_start_seconds: 4.,
                source_end_seconds: Some(6.),
                synchronized: false,
                speed_mode: AudioClipSpeedMode::Original,
                source_bpm: None,
                reverse: false,
                looping: true,
                fade_in_seconds: 0.,
                fade_out_seconds: 0.,
            },
        };
        assert_eq!(Viewport::for_clip(&clip).range(5.), 0. ..5.);
        clip.recording_duration_seconds = None;
        clip.media.source_end_seconds = Some(0.625);
        assert_eq!(Viewport::for_clip(&clip).range(5.), 0. ..0.625);
        clip.media.source_end_seconds = Some(6.);
        assert_eq!(passage(&clip, 5.), [Some(4. ..5.), None]);
        clip.media.source_end_seconds = None;
        assert_eq!(passage(&clip, 5.), [Some(4. ..5.), Some(0. ..1.)]);
        clip.media.reverse = true;
        assert_eq!(passage(&clip, 5.), [Some(0. ..1.), Some(4. ..5.)]);
    }
}
