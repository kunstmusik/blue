//! The host owns the revision-bound draft and commits a choice once. The
//! picker keeps slider movement local and shares the hex editor with its host.
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        input::{Input, InputEvent, InputState},
        slider::{Slider, SliderEvent, SliderState},
    },
    *,
};

// ColorPicker.tsx presents these authored RGB choices in two rows.
pub(crate) const PRESETS: [u32; 12] = [
    0xef4444, 0xf97316, 0xeab308, 0x22c55e, 0x06b6d4, 0x3b82f6, 0x8b5cf6, 0xec4899, 0xffffff,
    0x94a3b8, 0x475569, 0x111827,
];
const LABELS: [&str; 3] = ["Hue", "Saturation", "Lightness"];

pub(crate) struct ColorChosen(pub u32);

pub(crate) struct ColorPicker {
    input: Entity<InputState>,
    preview: u32,
    slider_pending: bool,
    sliders: [Entity<SliderState>; 3],
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ColorChosen> for ColorPicker {}

pub(crate) fn parse_hex(value: &str) -> Option<u32> {
    let digits = value.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn components(color: u32) -> [f32; 3] {
    let hsl = Hsla::from(rgb(color));
    [
        (hsl.h * 360.).round().min(359.),
        (hsl.s * 100.).round(),
        (hsl.l * 100.).round(),
    ]
}

fn color_from([h, s, l]: [f32; 3]) -> u32 {
    let c = hsla(h / 360., s / 100., l / 100., 1.).to_rgb();
    [c.r, c.g, c.b]
        .into_iter()
        .fold(0, |rgb, part| (rgb << 8) | (part * 255.).round() as u32)
}

impl ColorPicker {
    pub(crate) fn slider_pending(&self) -> bool {
        self.slider_pending
    }

    pub(crate) fn new(
        input: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let preview = parse_hex(input.read(cx).value().as_ref()).unwrap_or_default();
        let mut subscriptions =
            vec![
                cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                    if matches!(event, InputEvent::Change)
                        && let Some(color) = parse_hex(input.read(cx).value().as_ref())
                    {
                        this.preview = color;
                        for (slider, value) in this.sliders.iter().zip(components(color)) {
                            slider.update(cx, |state, cx| state.set_value(value, window, cx));
                        }
                        cx.notify();
                    }
                }),
            ];
        let [h, s, l] = components(preview);
        let sliders = [(h, 359.), (s, 100.), (l, 100.)].map(|(value, max)| {
            let slider = cx.new(|_| SliderState::new().max(max).step(1.).default_value(value));
            subscriptions.push(
                cx.subscribe_in(&slider, window, |this, _, event, window, cx| match event {
                    SliderEvent::Change(_) => {
                        this.slider_pending = true;
                        let parts = this.sliders.each_ref().map(|s| s.read(cx).value().start());
                        this.preview = color_from(parts);
                        let hex = format!("#{:06x}", this.preview);
                        this.input
                            .update(cx, |input, cx| input.set_value(hex, window, cx));
                        cx.notify();
                    }
                    SliderEvent::Release(_) => {
                        this.slider_pending = false;
                        // A keyboard step sends its own Release. Keep the picker
                        // open for subsequent steps until Enter or dismissal.
                        if !window.last_input_was_keyboard() {
                            cx.emit(ColorChosen(this.preview));
                        }
                    }
                }),
            );
            slider
        });
        Self {
            input,
            preview,
            slider_pending: false,
            sliders,
            _subscriptions: subscriptions,
        }
    }
}

// GPUI paints shadows in order. A dark separator isolates the keyboard
// ring from both the authored fill and the pointer hover border.
pub(crate) fn preset_focus(rem: Pixels) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into())
            .spread_radius(unit(3.).to_pixels(rem)),
        BoxShadow::new(px(0.), px(0.), rgb(palette::CANVAS).into())
            .spread_radius(unit(1.).to_pixels(rem)),
    ]
}

impl Render for ColorPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = rgb(palette::SURFACE_EDGE);
        let frame = || div().border_1().rounded(unit(4.)).border_color(border);
        let presets = PRESETS.chunks(6).enumerate().map(|(row, colors)| {
            div()
                .flex()
                .gap(unit(6.))
                .children(colors.iter().copied().enumerate().map(|(col, color)| {
                    let index = row * 6 + col;
                    frame()
                        .id(("color-preset", index))
                        .role(Role::Button)
                        .aria_label(format!("Set color #{color:06x}"))
                        .tab_index(0)
                        .focus_visible(|s| s.shadow(preset_focus(window.rem_size())))
                        .debug_selector(move || format!("color-picker-preset-{index}"))
                        .flex_1()
                        .h(unit(20.))
                        .bg(rgb(color))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(palette::PRIMARY)))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(ColorChosen(color))))
                }))
        });
        let sliders = self.sliders.iter().zip(LABELS).map(|(state, label)| {
            div()
                .flex()
                .items_center()
                .gap(unit(8.))
                .h(unit(16.))
                .child(
                    div()
                        .w(unit(62.))
                        .flex_none()
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .debug_selector(move || format!("color-picker-{label}"))
                        .on_key_down(cx.listener(|picker, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "enter" && !picker.slider_pending {
                                cx.stop_propagation();
                                cx.emit(ColorChosen(picker.preview));
                            }
                        }))
                        .child(
                            Slider::new(state)
                                .accessibility_label(label)
                                .text_color(rgb(palette::PRIMARY))
                                .bg(rgb(palette::PRIMARY)),
                        ),
                )
                .child(
                    div()
                        .w(unit(26.))
                        .flex_none()
                        .text_right()
                        .text_color(rgb(palette::MUTED))
                        .child(format!("{:.0}", state.read(cx).value().start())),
                )
        });
        div()
            .flex()
            .flex_col()
            .w(unit(240.))
            .rounded(unit(5.))
            .border_1()
            .border_color(border)
            .p(unit(12.))
            .gap(unit(12.))
            .bg(rgb(palette::POPOVER))
            .text_color(rgb(palette::FOREGROUND))
            .font_weight(FontWeight::NORMAL)
            .blue_text(TextRole::Body)
            .child(frame().h(unit(36.)).bg(rgb(self.preview)))
            .child(div().flex().flex_col().gap(unit(6.)).children(presets))
            .child(div().flex().flex_col().gap(unit(8.)).children(sliders))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child("Hex")
                    .child(
                        frame()
                            .flex_1()
                            .h(unit(26.))
                            .flex()
                            .items_center()
                            .px(unit(8.))
                            .bg(rgb(palette::CANVAS))
                            .debug_selector(|| "color-picker-hex".into())
                            .child(
                                Input::new(&self.input)
                                    .appearance(false)
                                    .aria_label("Hex color")
                                    .blue_text(TextRole::Body),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{color_from, components, parse_hex};

    #[test]
    fn hex_and_integer_controls_match_the_electron_picker() {
        assert_eq!(parse_hex("#467DB6"), Some(0x467db6));
        for bad in ["#fff", "467db6", "#ff000000", "#+12345", "#467dbz"] {
            assert_eq!(parse_hex(bad), None);
        }
        assert_eq!(components(0x467db6), [211., 44., 49.]);
        assert_eq!(color_from([120., 100., 50.]), 0x00ff00);
        assert_eq!(color_from([0., 0., 100.]), 0xffffff);
    }
}
