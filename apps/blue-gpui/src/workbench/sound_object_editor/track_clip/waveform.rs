//! Draw the full recording and mark the portion used by the authored placement.
use crate::style::{palette, unit};
use blue_data::project::TrackClipDetails;
use blue_host::AudioWaveform;
use gpui_kit::{prelude::FluentBuilder, *};
use std::{ops::Range, sync::Arc};

pub(super) fn view(source: Arc<AudioWaveform>, clip: &TrackClipDetails) -> Div {
    let duration = source.duration_seconds;
    let ranges = passage(clip, duration);
    let step = ruler_step(duration);
    let precision = if step < 1. {
        (-step.log10().floor()).clamp(1., 6.) as usize
    } else {
        1
    };
    let ticks = (1..=7)
        .map(|i| i as f64 * step)
        .take_while(|v| *v < duration);
    let ruler = div()
        .relative()
        .h(unit(21.))
        .flex_none()
        .overflow_hidden()
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::PANEL_HEADER))
        .text_color(rgb(palette::MUTED))
        .child(
            div()
                .absolute()
                .left(unit(4.))
                .child(format!("{:.precision$}s", 0.)),
        )
        .children(ticks.map(|second| {
            div()
                .absolute()
                .left(relative((second / duration) as f32))
                .top_0()
                .h_full()
                .px(unit(4.))
                .border_l_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .child(format!("{second:.precision$}s"))
        }));
    let sampled = source.sampled;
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
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| paint(bounds, &source, &ranges, window),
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
    ranges: &[Option<Range<f64>>; 2],
    window: &mut Window,
) {
    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) || source.channels.is_empty() {
        return;
    }
    let x = |second: f64| {
        bounds.left() + bounds.size.width * (second / source.duration_seconds).clamp(0., 1.) as f32
    };
    for range in ranges.iter().flatten() {
        window.paint_quad(fill(
            Bounds::new(
                point(x(range.start), bounds.top()),
                size(x(range.end) - x(range.start), bounds.size.height),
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
        if let Some(&(_, first)) = peaks.first() {
            let spacing = bounds.size.width / peaks.len() as f32;
            let position = |index: usize, sample: f32| {
                point(
                    bounds.left() + spacing * (index as f32 + 0.5),
                    center - height * 0.4 * sample,
                )
            };
            let envelope = |path: &mut PathBuilder| {
                path.move_to(position(0, first));
                for (index, &(_, high)) in peaks.iter().enumerate().skip(1) {
                    path.line_to(position(index, high));
                }
                for (index, &(low, _)) in peaks.iter().enumerate().rev() {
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
    use super::passage;
    use blue_data::{
        project::{AudioClipMediaView, AudioClipSpeedMode, TrackClipDetails},
        time::TimeValue,
    };

    #[test]
    fn shows_explicit_excerpt_and_maps_legacy_wrapping_into_source_space() {
        let mut clip = TrackClipDetails {
            start: TimeValue::Beats(0.),
            duration: TimeValue::Seconds(2.),
            elapsed_seconds: Some(2.),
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
