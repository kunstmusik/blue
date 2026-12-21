//! A viewport projects the waveform, passage and ruler in source seconds.
use super::{Selection, SoundObjectEditor, State, WaveformPreview};
use crate::style::{palette, unit};
use blue_data::project::TrackClipDetails;
use blue_host::AudioWaveform;
use gpui_kit::{
    component::{Disableable, Sizable, Size as ButtonSize, button::Button},
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, ops::Range, rc::Rc, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Viewport {
    zoom: f64,
    start: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.,
            start: 0.,
        }
    }
}

#[derive(Clone, Copy)]
enum ViewEdit {
    Zoom {
        factor: f64,
        anchor: f64,
        precision: f64,
    },
    Pan(f64),
    Reset,
}

impl Viewport {
    fn range(self, duration: f64) -> Range<f64> {
        let span = duration / self.zoom;
        let start = self.start.clamp(0., duration - span);
        start..(start + span).min(duration)
    }

    fn apply(&mut self, edit: ViewEdit, duration: f64) {
        let before = self.range(duration);
        let span = before.end - before.start;
        match edit {
            ViewEdit::Reset => *self = Self::default(),
            ViewEdit::Pan(amount) => self.start = before.start + amount * span,
            ViewEdit::Zoom {
                factor,
                anchor,
                precision,
            } => {
                let anchor = anchor.clamp(0., 1.);
                let next = ((self.zoom * factor * precision).round() / precision).clamp(1., 32.);
                self.zoom = next;
                self.start = before.start + anchor * (span - duration / next);
            }
        }
        self.start = self.range(duration).start;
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
        let before = state.viewport;
        state.viewport.apply(edit, waveform.duration_seconds);
        if before != state.viewport {
            cx.notify();
        }
        true
    }

    pub(super) fn track_zoom_controls(&self, state: &State, cx: &Context<Self>) -> Div {
        let selection = &state.selection;
        let presentation = self.presentation;
        let button = |id: &'static str, label: String, accessible: &'static str, edit, disabled| {
            let selection = selection.clone();
            Button::new(id)
                .debug_selector(move || id.into())
                .with_size(ButtonSize::Small)
                .outline()
                .label(label)
                .accessibility_label(accessible)
                .disabled(disabled)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.change_track_view(&selection, presentation, edit, window, cx);
                }))
        };
        let zoom = state.viewport.zoom;
        div()
            .flex()
            .gap(unit(2.))
            .child(button(
                "track-wave-zoom-out",
                "−".into(),
                "Zoom out waveform",
                ViewEdit::Zoom {
                    factor: 1. / 1.5,
                    anchor: 0.,
                    precision: 100.,
                },
                zoom <= 1.,
            ))
            .child(button(
                "track-wave-zoom-reset",
                format!("{:.0}%", zoom * 100.),
                "Reset waveform zoom",
                ViewEdit::Reset,
                zoom <= 1.,
            ))
            .child(button(
                "track-wave-zoom-in",
                "+".into(),
                "Zoom in waveform",
                ViewEdit::Zoom {
                    factor: 1.5,
                    anchor: 0.,
                    precision: 100.,
                },
                zoom >= 32.,
            ))
    }
}

pub(super) fn view(
    source: Arc<AudioWaveform>,
    state: &State,
    presentation: u64,
    cx: &Context<SoundObjectEditor>,
) -> Div {
    let duration = source.duration_seconds;
    let viewport = state.viewport.range(duration);
    let span = viewport.end - viewport.start;
    let ranges = passage(&state.clip, duration);
    let step = ruler_step(span);
    let precision = if step < 1. {
        (-step.log10().floor()).clamp(1., 6.) as usize
    } else {
        1
    };
    let first = (viewport.start / step).ceil() * step;
    let ticks = (0..=7)
        .map(|i| first + i as f64 * step)
        .take_while(|v| *v < viewport.end);
    let ruler = div()
        .relative()
        .h(unit(21.))
        .flex_none()
        .overflow_hidden()
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::PANEL_HEADER))
        .text_color(rgb(palette::MUTED))
        .children(ticks.map(|second| {
            div()
                .absolute()
                .left(relative(((second - viewport.start) / span) as f32))
                .top_0()
                .h_full()
                .px(unit(4.))
                .border_l_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .child(format!("{second:.precision$}s"))
        }));
    let sampled = source.sampled;
    let selection = state.selection.clone();
    let geometry = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let measured = geometry.clone();
    let visible = viewport.clone();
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
            .label(label)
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
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .bg(rgb(palette::FIELD_BACKGROUND))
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
                            precision: 1000.,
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
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            measured.set(Some(bounds));
                            paint(bounds, &source, &visible, &ranges, window);
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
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
        .when(state.viewport.zoom > 1., |editor| {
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

fn ruler_step(duration: f64) -> f64 {
    let desired = duration / 6.;
    let power = 10_f64.powf(desired.log10().floor());
    let rounded = [1., 2., 5., 10.]
        .into_iter()
        .find(|factor| factor * power >= desired)
        .unwrap_or(10.);
    rounded * power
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

fn paint(
    bounds: Bounds<Pixels>,
    source: &AudioWaveform,
    viewport: &Range<f64>,
    ranges: &[Option<Range<f64>>; 2],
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
        let total = peaks.len();
        let first_bin = (viewport.start / source.duration_seconds * total as f64).floor() as usize;
        let past_last = (viewport.end / source.duration_seconds * total as f64).ceil() as usize;
        if let Some(visible) = peaks.get(first_bin..past_last.min(total))
            && let Some(&(_, first)) = visible.first()
        {
            let step = source.duration_seconds / total as f64;
            let position = |index: usize, sample: f32| {
                point(
                    x(step * (first_bin as f64 + index as f64 + 0.5)),
                    center - height * 0.4 * sample,
                )
            };
            let envelope = |path: &mut PathBuilder| {
                path.move_to(position(0, first));
                for (index, &(_, high)) in visible.iter().enumerate().skip(1) {
                    path.line_to(position(index, high));
                }
                for (index, &(low, _)) in visible.iter().enumerate().rev() {
                    path.line_to(position(index, low));
                }
                path.close();
            };
            let mut shape = PathBuilder::fill();
            envelope(&mut shape);
            if let Ok(path) = shape.build() {
                window.paint_path(path, rgb(palette::FOREGROUND).opacity(0.3));
            }
            let mut outline = PathBuilder::stroke(px(1.));
            envelope(&mut outline);
            if let Ok(path) = outline.build() {
                window.paint_path(path, rgb(palette::FOREGROUND).opacity(0.8));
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ViewEdit, Viewport, passage};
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
                precision: 100.,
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
                precision: 100.,
            },
            20.,
        );
        assert_eq!(view.zoom, 32.);
        assert_eq!(view.range(20.).end, 5.);
        view.apply(ViewEdit::Reset, 20.);
        assert_eq!(view.range(20.), 0. ..20.);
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
        assert_eq!(passage(&clip, 5.), [Some(4. ..5.), None]);
        clip.media.source_end_seconds = None;
        assert_eq!(passage(&clip, 5.), [Some(4. ..5.), Some(0. ..1.)]);
        clip.media.reverse = true;
        assert_eq!(passage(&clip, 5.), [Some(0. ..1.), Some(4. ..5.)]);
    }
}
