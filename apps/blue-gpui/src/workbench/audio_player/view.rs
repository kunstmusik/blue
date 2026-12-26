use super::AudioFilePlayer;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{cell::Cell, rc::Rc};

const WAVE_PEAK: u32 = 0x638cff;
const WAVE_ZERO: u32 = 0x7896d238;
const WAVE_PLACEHOLDER: u32 = 0x788caa40;

impl Render for AudioFilePlayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.media.is_some();
        let (verb, glyph) = if self.playing {
            ("Pause", IconName::Pause)
        } else {
            ("Play", IconName::Play)
        };
        let loop_label = if self.looping {
            "Disable Loop"
        } else {
            "Enable Loop"
        };
        let duration = self.media.as_ref().map_or(0., |media| media.duration());

        div()
            .id("audio-file-player")
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .p(unit(8.))
            .overflow_y_scroll()
            .bg(rgb(palette::BACKGROUND))
            .child(
                div().flex().flex_none().child(
                    button("audio-preview-open", "Open", false, cx)
                        .h(unit(26.))
                        .px(unit(8.))
                        .blue_text(TextRole::Body)
                        .blue_label("Open")
                        .on_click(cx.listener(|this, _, window, cx| this.pick(window, cx))),
                ),
            )
            .child(self.waveform(cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .min_w_0()
                    .items_center()
                    .gap(unit(6.))
                    .child(
                        button("audio-preview-play", verb, self.playing, cx)
                            .size(unit(28.))
                            .px_0()
                            .disabled(!ready)
                            .when(!ready, |button| button.opacity(0.5))
                            .child(Icon::new(glyph).size(unit(16.)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_playback(cx);
                            })),
                    )
                    .child(
                        button("audio-preview-loop", loop_label, self.looping, cx)
                            .size(unit(28.))
                            .px_0()
                            .disabled(!ready)
                            .when(!ready, |button| button.opacity(0.5))
                            .child(Icon::new(IconName::Repeat).size(unit(16.)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_loop(cx);
                            })),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .ml_auto()
                            .font_family(cx.theme().mono_font_family.clone())
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::MUTED))
                            .child(format!(
                                "{} / {}",
                                audio_time(self.position),
                                audio_time(duration)
                            )),
                    ),
            )
            .when_some(self.error.clone(), |panel, error| {
                panel.child(
                    div()
                        .flex_none()
                        .rounded(unit(4.))
                        .border_1()
                        .border_color(rgb(palette::DANGER).opacity(0.4))
                        .bg(rgb(palette::SURFACE))
                        .px(unit(8.))
                        .py(unit(4.))
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::DANGER))
                        .child(error),
                )
            })
            .child(self.metadata())
    }
}

impl AudioFilePlayer {
    fn preview_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) || event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        let key = event.keystroke.key.as_str();
        // Holding a key must never repeatedly launch the preview engine or picker.
        if event.is_held {
            return;
        }
        match key {
            "o" => self.pick(window, cx),
            "escape" if self.pending.is_some() => {
                self.clear(cx);
                cx.notify();
            }
            "escape" if self.playing || self.position > 0. => {
                self.stop(cx);
                self.position = 0.;
                cx.notify();
            }
            _ if self.media.is_none() => return,
            "space" => self.toggle_playback(cx),
            "l" => self.toggle_loop(cx),
            "left" | "right" | "home" | "end" => {
                let Some(media) = &self.media else { return };
                let duration = media.duration();
                let next = match key {
                    "home" => 0.,
                    "end" => duration,
                    "left" => (self.position - 1.).max(0.),
                    _ => (self.position + 1.).min(duration),
                };
                if next != self.position {
                    self.seek(next / duration, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn toggle_loop(&mut self, cx: &mut Context<Self>) {
        self.looping = !self.looping;
        cx.notify();
    }

    fn waveform(&self, cx: &Context<Self>) -> impl IntoElement {
        let frame = div()
            .id("audio-preview-waveform")
            .track_focus(&self.focus)
            .tab_index(0)
            .role(Role::Group)
            .aria_label("Audio preview. O to open, Space to play or pause, arrows to seek, L to loop, Escape to stop.")
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .on_key_down(cx.listener(Self::preview_key))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w_full()
            .h(unit(64.))
            .overflow_hidden()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::LIST_BACKGROUND))
            .text_color(rgb(palette::MUTED))
            .blue_text(TextRole::Body);
        let Some(media) = &self.media else {
            return frame.child(if self.pending.is_some() {
                "Loading audio…"
            } else if self.path.is_some() {
                "Audio unavailable"
            } else {
                "No File Selected"
            });
        };
        let peaks = media.inspection.waveform.channels[0].clone();
        let fraction = (self.position / media.duration()).clamp(0., 1.) as f32;
        let bounds = Rc::new(Cell::<Option<Bounds<Pixels>>>::new(None));
        frame
            .cursor_pointer()
            .on_click(cx.listener({
                let bounds = bounds.clone();
                move |this, event: &ClickEvent, _, cx| {
                    // GPUI also emits clicks on Enter and Space release. Only a
                    // pointer click carries a meaningful waveform coordinate.
                    if matches!(event, ClickEvent::Mouse(_))
                        && let Some(bounds) = bounds.get().filter(|b| b.size.width > px(0.))
                    {
                        this.seek(
                            f64::from((event.position().x - bounds.left()) / bounds.size.width),
                            cx,
                        );
                    }
                }
            }))
            .child(
                canvas(
                    move |area, _, _| bounds.set(Some(area)),
                    move |area, _, window, _| draw_waveform(area, &peaks, fraction, window),
                )
                .size_full(),
            )
    }

    fn metadata(&self) -> Div {
        let preview = self.media.as_ref().map(|media| &media.inspection);
        let value = |text: Option<String>| text.unwrap_or_else(|| "—".into());
        let rows = [
            (
                "File",
                value(self.path.as_ref().map(|path| path.display().to_string())),
            ),
            (
                "Duration",
                value(
                    self.media
                        .as_ref()
                        .map(|media| audio_time(media.duration())),
                ),
            ),
            (
                "Sample Rate",
                value(preview.map(|meta| format!("{} Hz", grouped(meta.sample_rate)))),
            ),
            (
                "Channels",
                value(preview.map(|meta| meta.waveform.channels.len().to_string())),
            ),
            ("Size", value(preview.map(|meta| file_size(meta.bytes)))),
        ];
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(unit(4.))
            .px(unit(12.))
            .py(unit(8.))
            .blue_text(TextRole::Callout)
            .children(rows.into_iter().map(|(label, value)| {
                div()
                    .min_w_0()
                    .flex()
                    .gap(unit(12.))
                    .child(
                        div()
                            .w(unit(68.))
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::MUTED))
                            .child(label),
                    )
                    .child(
                        div()
                            .id(label)
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(palette::FOREGROUND))
                            .child(value.clone())
                            .tooltip(move |window, cx| {
                                Tooltip::new(value.clone()).build(window, cx)
                            }),
                    )
            }))
    }
}

fn button(id: &'static str, label: &'static str, selected: bool, cx: &App) -> Button {
    let (fill, edge, foreground, hover) = if selected {
        (
            palette::PRIMARY,
            palette::PRIMARY,
            palette::ON_PRIMARY,
            palette::PRIMARY_HOVER,
        )
    } else {
        (
            palette::SURFACE,
            palette::SURFACE_EDGE,
            palette::FOREGROUND,
            palette::BUTTON_HOVER,
        )
    };
    let variant = ButtonCustomVariant::new(cx)
        .foreground(rgb(foreground).into())
        .hover(rgb(hover).into())
        .active(rgb(hover).into());
    Styled::rounded(
        Button::new(id)
            .custom(variant)
            .accessibility_label(label)
            .tooltip(label)
            .bg(rgb(fill))
            .text_color(rgb(foreground))
            .border_1()
            .border_color(rgb(edge)),
        unit(4.),
    )
}

fn draw_waveform(area: Bounds<Pixels>, peaks: &[(f32, f32)], fraction: f32, window: &mut Window) {
    let center = area.top() + area.size.height / 2.;
    let zero = if peaks.is_empty() {
        WAVE_PLACEHOLDER
    } else {
        WAVE_ZERO
    };
    window.paint_quad(fill(
        Bounds::new(point(area.left(), center), size(area.size.width, px(1.))),
        rgba(zero),
    ));
    if !peaks.is_empty() {
        let amplitude = (area.size.height / 2. - px(2.)).max(px(0.));
        let step = area.size.width / peaks.len() as f32;
        let envelope = |builder: &mut PathBuilder| {
            let at = |i: usize, sample: f32| {
                point(
                    area.left() + step * (i as f32 + 0.5),
                    center - amplitude * sample,
                )
            };
            builder.move_to(at(0, peaks[0].1));
            for (i, &(_, high)) in peaks.iter().enumerate().skip(1) {
                builder.line_to(at(i, high));
            }
            for (i, &(low, _)) in peaks.iter().enumerate().rev() {
                builder.line_to(at(i, low));
            }
            builder.close();
        };
        let mut shape = PathBuilder::fill();
        envelope(&mut shape);
        if let Ok(path) = shape.build() {
            window.paint_path(path, rgb(WAVE_PEAK).opacity(0.32));
        }
        let mut outline = PathBuilder::stroke(px(1.));
        envelope(&mut outline);
        if let Ok(path) = outline.build() {
            window.paint_path(path, rgb(WAVE_PEAK));
        }
    }
    let x = area.left() + (area.size.width - px(1.5)).max(px(0.)) * fraction;
    window.paint_quad(fill(
        Bounds::new(point(x, area.top()), size(px(1.5), area.size.height)),
        rgb(palette::CURVE_ALERT),
    ));
}

pub(super) fn audio_time(seconds: f64) -> String {
    let milliseconds = (seconds * 1000.).round() as u64;
    let minutes = milliseconds / 60_000;
    let seconds = (milliseconds / 1000) % 60;
    let remainder = milliseconds % 1000;
    format!("{minutes:02}:{seconds:02}.{remainder:03}")
}

fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (value, unit) = if bytes < 1024 * 1024 {
        (bytes as f64 / 1024., "KB")
    } else if bytes < 1024 * 1024 * 1024 {
        (bytes as f64 / (1024. * 1024.), "MB")
    } else {
        (bytes as f64 / (1024. * 1024. * 1024.), "GB")
    };
    let decimals = if value < 10. { 2 } else { 1 };
    format!("{value:.decimals$} {unit}")
}

fn grouped(hz: u32) -> String {
    if hz < 1000 {
        hz.to_string()
    } else {
        format!("{},{:03}", grouped(hz / 1000), hz % 1000)
    }
}
