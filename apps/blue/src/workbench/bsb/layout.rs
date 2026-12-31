//! Resolved performance geometry in unzoomed canvas coordinates.
use blue_data::project::{BsbInterface, BsbKind, BsbOrientation, BsbWidget};
use gpui_kit::{App, WindowTextSystem, component::ActiveTheme};
#[cfg(test)]
mod tests;
mod text;
pub(super) use text::TextLine;
use text::{Measure, roboto, text_size};

const SCROLL_PADDING: f32 = 10.;
const EFFECT_BOTTOM_PADDING: f32 = 8.;
const GROUP_BORDER: f32 = 1.;
const GROUP_PADDING: f32 = 10.;
const MIN_GROUP_BODY: f32 = 20.;
const SLIDER_WIDTH: f32 = 50.;
const SLIDER_HEIGHT: f32 = 30.;
const XY_READOUT_HEIGHT: f32 = 18.;
const LINE_SELECTOR_HEIGHT: f32 = 28.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rect {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

impl Rect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn right(self) -> f32 {
        self.x + self.w
    }
    fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub(super) fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub(super) fn clipped_to(self, bounds: Self) -> Self {
        let x = self.x.max(bounds.x);
        let y = self.y.max(bounds.y);
        Self::new(
            x,
            y,
            (self.right().min(bounds.right()) - x).max(0.),
            (self.bottom().min(bounds.bottom()) - y).max(0.),
        )
    }

    fn inset(self) -> Self {
        Self::new(
            self.x + 1.,
            self.y + 1.,
            (self.w - 2.).max(0.),
            (self.h - 2.).max(0.),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SliderRects {
    pub(super) outer: Rect,
    pub(super) body: Rect,
    pub(super) value: Option<Rect>,
}

#[derive(Clone, Debug)]
pub(super) struct Placed {
    /// Geometry carries the detached widget, with group children in their own items.
    pub(super) widget: BsbWidget,
    pub(super) outer: Rect,
    pub(super) body: Rect,
    pub(super) label: Option<Rect>,
    pub(super) value: Option<Rect>,
    pub(super) sliders: Vec<SliderRects>,
    pub(super) text: Vec<TextLine>,
}

#[derive(Clone, Debug)]
pub(super) struct Layout {
    pub(super) width: f32,
    pub(super) height: f32,
    /// Descendants follow their group's background. Siblings retain authored order.
    pub(super) items: Vec<Placed>,
}

pub(super) fn option_text(name: &str, value: &str, index: usize, cx: &App) -> String {
    let text = if name.is_empty() { value } else { name };
    if text.is_empty() {
        return format!("Item {index}");
    }
    if !text.trim_start().starts_with('<') {
        return text.to_owned();
    }
    let metrics = Measure::new(
        WindowTextSystem::new(cx.text_system().clone()),
        cx.theme().font_family.as_ref(),
    );
    metrics
        .label(text, &roboto(13.))
        .iter()
        .map(|line| {
            line.runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Layout {
    pub(super) fn new(interface: &BsbInterface, cx: &App) -> Self {
        Self::widgets(&interface.widgets, cx)
    }

    pub(super) fn effect(interface: &BsbInterface, cx: &App) -> Self {
        let mut layout = Self::widgets_with_padding(&interface.widgets, EFFECT_BOTTOM_PADDING, cx);
        // Electron's frame estimate uses a fixed width for a standalone
        // label. Keep the measured glyph extent, but let its trailing space
        // share the control inset. Nested groups retain their entire bounds.
        layout.width = layout
            .items
            .iter()
            .map(|item| {
                let inset = if matches!(item.widget.kind, BsbKind::Label { .. }) {
                    4.
                } else {
                    SCROLL_PADDING
                };
                item.outer.right() + inset
            })
            .fold(1., f32::max);
        if layout.items.is_empty() {
            layout.width = 320.;
            layout.height = 200.;
        }
        layout
    }

    pub(super) fn widgets(widgets: &[BsbWidget], cx: &App) -> Self {
        Self::widgets_with_padding(widgets, SCROLL_PADDING, cx)
    }

    fn widgets_with_padding(widgets: &[BsbWidget], bottom_padding: f32, cx: &App) -> Self {
        Self::measure_widgets(
            widgets,
            &Measure::new(
                WindowTextSystem::new(cx.text_system().clone()),
                cx.theme().font_family.as_ref(),
            ),
            bottom_padding,
        )
    }

    #[cfg(all(test, target_os = "macos"))]
    fn measure(interface: &BsbInterface, measure: &Measure) -> Self {
        Self::measure_widgets(&interface.widgets, measure, SCROLL_PADDING)
    }

    fn measure_widgets(widgets: &[BsbWidget], measure: &Measure, bottom_padding: f32) -> Self {
        let mut items = Vec::new();
        for widget in widgets.iter().cloned() {
            place(widget, 0., 0., measure, &mut items);
        }
        let (right, bottom) = items.iter().fold((1_f32, 1_f32), |(right, bottom), item| {
            (
                right.max(item.outer.right()),
                bottom.max(item.outer.bottom()),
            )
        });
        Self {
            width: right + SCROLL_PADDING,
            height: bottom + bottom_padding,
            items,
        }
    }
}

fn place(
    mut widget: BsbWidget,
    origin_x: f32,
    origin_y: f32,
    measure: &Measure,
    items: &mut Vec<Placed>,
) -> Rect {
    let x = origin_x + widget.x as f32;
    let y = origin_y + widget.y as f32;
    let group = match &mut widget.kind {
        BsbKind::Group { children, .. } => Some(std::mem::take(children)),
        _ => None,
    };
    let index = items.len();
    items.push(Placed {
        widget,
        outer: Rect::default(),
        body: Rect::default(),
        label: None,
        value: None,
        sliders: Vec::new(),
        text: Vec::new(),
    });

    if let Some(children) = group {
        let BsbKind::Group {
            title,
            title_enabled,
            width,
            height,
            font,
            ..
        } = &items[index].widget.kind
        else {
            unreachable!("only groups have children")
        };
        let text = if *title_enabled && !title.is_empty() {
            measure.label(title, font)
        } else {
            Vec::new()
        };
        let (title_width, title_height) = text_size(&text);
        let title_height = if text.is_empty() {
            0.
        } else {
            title_height.max(20.)
        };
        let (mut w, mut h) = (
            (*width as f32).max(title_width + 2.).max(MIN_GROUP_BODY),
            (*height as f32).max(MIN_GROUP_BODY),
        );
        // The border shifts child coordinates, while the padding is computed
        // from their authored local offsets as in the Electron renderer.
        let child_x = x + GROUP_BORDER;
        let child_y = y + title_height + GROUP_BORDER;
        for child in children {
            let right = child.x as f32;
            let bottom = child.y as f32;
            let extent = place(child, child_x, child_y, measure, items);
            w = w.max(right + extent.w + GROUP_PADDING);
            h = h.max(bottom + extent.h + GROUP_PADDING);
        }
        let item = &mut items[index];
        item.outer = Rect::new(x, y, w, h + title_height);
        item.body = Rect::new(x, y + title_height, w, h);
        item.label = (title_height > 0.).then(|| Rect::new(x, y, w, title_height));
        item.text = text;
    } else {
        place_leaf(&mut items[index], x, y, measure);
    }
    items[index].outer
}

fn place_leaf(item: &mut Placed, x: f32, y: f32, measure: &Measure) {
    use BsbKind::*;
    match &item.widget.kind {
        Group { .. } => unreachable!("groups have their own layout"),
        Label { label, font } => {
            item.text = measure.label(label, font);
            let (width, height) = text_size(&item.text);
            item.outer = Rect::new(x, y, width + 1., height.max(16.) + 1.);
            item.body = item.outer;
        }
        Knob {
            width,
            label,
            label_enabled,
            font,
            value_display_enabled,
            ..
        } => {
            let diameter = (*width as f32).max(1.);
            let (mut caption_width, mut caption_height) = (0., 0.);
            if *label_enabled {
                item.text = measure.label(label, font);
                (caption_width, caption_height) = text_size(&item.text);
                caption_height = caption_height.max(16.);
            }
            let width = diameter.max(caption_width);
            let value_height = if *value_display_enabled { 16. } else { 0. };
            item.outer = Rect::new(x, y, width, caption_height + diameter + value_height);
            item.body = Rect::new(
                x + (width - diameter) * 0.5,
                y + caption_height,
                diameter,
                diameter,
            );
            item.label = label_enabled.then(|| Rect::new(x, y, width, caption_height));
            item.value = value_display_enabled
                .then(|| Rect::new(x, item.body.bottom(), width, value_height));
        }
        Slider {
            orientation,
            length,
            value_display_enabled,
            ..
        } => {
            let slider = slider_rects(x, y, *orientation, *length, *value_display_enabled);
            item.outer = slider.outer;
            item.body = slider.body;
            item.value = slider.value;
        }
        SliderBank {
            orientation,
            length,
            gap,
            value_display_enabled,
            sliders,
            ..
        } => {
            let gap = (*gap as f32).max(0.);
            let horizontal = *orientation == BsbOrientation::Horizontal;
            let total = slider_rects(x, y, *orientation, *length, *value_display_enabled).outer;
            let count = sliders.len().max(1) as f32;
            item.outer = if horizontal {
                Rect::new(x, y, total.w, count * total.h + (count - 1.) * gap)
            } else {
                Rect::new(x, y, count * total.w + (count - 1.) * gap, total.h)
            };
            item.body = item.outer.inset();
            item.sliders = (0..sliders.len())
                .map(|index| {
                    // Bank length and gap determine display positions.
                    let offset = index as f32 * (if horizontal { total.h } else { total.w } + gap);
                    let (dx, dy) = if horizontal {
                        (0., offset)
                    } else {
                        (offset, 0.)
                    };
                    slider_rects(
                        item.body.x + dx,
                        item.body.y + dy,
                        *orientation,
                        *length,
                        *value_display_enabled,
                    )
                })
                .collect();
        }
        XyController {
            width,
            height,
            value_display_enabled,
            ..
        } => {
            // Loaded Electron snapshots count this readout twice. The authored
            // axis dimensions and Java view describe a plane with one readout.
            let readout = if *value_display_enabled {
                XY_READOUT_HEIGHT
            } else {
                0.
            };
            item.outer = Rect::new(
                x,
                y,
                (*width as f32).max(1.),
                (*height as f32).max(1.) + readout,
            );
            let inside = item.outer.inset();
            let readout = inside.h.min(readout);
            item.body = Rect::new(inside.x, inside.y, inside.w, inside.h - readout);
            item.value = value_display_enabled
                .then(|| Rect::new(inside.x, item.body.bottom(), inside.w, readout));
        }
        Dropdown {
            items,
            font_size,
            selected_index,
            ..
        } => {
            let size = (*font_size as f32).max(1.);
            let style = roboto(size);
            let mut width: f32 = 0.;
            for (index, entry) in items.iter().enumerate() {
                let text = if entry.name.is_empty() {
                    &entry.value
                } else {
                    &entry.name
                };
                let runs = measure.label(text, &style);
                width = width.max(text_size(&runs).0);
                if index == *selected_index {
                    item.text = runs;
                }
            }
            if width == 0. {
                let name = if item.widget.name.is_empty() {
                    "Dropdown"
                } else {
                    &item.widget.name
                };
                item.text = measure.label(name, &style);
                width = text_size(&item.text).0;
            }
            item.outer = Rect::new(x, y, (width + 34.).max(40.), (size + 8.).max(24.));
            item.body = item.outer;
        }
        CheckBox { label, .. } => {
            item.text = measure.label(label, &roboto(12.));
            let (width, height) = text_size(&item.text);
            let height = height.max(20.);
            item.outer = Rect::new(x, y, width + 20., height);
            item.body = Rect::new(x, y + (height - 13.) * 0.5, 13., 13.);
            item.label = Some(Rect::new(x + 19., y, width + 1., height));
        }
        Value { .. } => {
            item.outer = Rect::new(x, y, 60., 24.);
            item.body = item.outer;
        }
        TextField { width, .. } => {
            item.outer = Rect::new(x, y, (*width as f32).max(1.), 30.);
            item.body = item.outer.inset();
        }
        FileSelector { width, .. } => {
            item.outer = Rect::new(x, y, (*width as f32).max(2.) + 30., 30.);
            let inside = item.outer.inset();
            item.body = Rect::new(inside.x, inside.y, inside.w - 30., inside.h);
            item.value = Some(Rect::new(item.body.right(), inside.y, 30., inside.h));
        }
        SubChannelDropdown { channel_output, .. } => {
            item.text = measure.label(channel_output, &roboto(13.));
            let (measured, _) = text_size(&item.text);
            // Preserve Electron's trigger and chevron reservation, allowing
            // additional room when measured glyphs need it.
            let chars = item
                .text
                .iter()
                .flat_map(|line| &line.runs)
                .map(|run| run.text.encode_utf16().count())
                .sum::<usize>();
            let reserve = (chars as f32 * (13. * 0.58)).ceil() + 2.;
            item.outer = Rect::new(x, y, (measured.max(reserve) + 36.).max(88.), 24.);
            item.body = item.outer;
        }
        LineObject { width, height, .. } => {
            item.outer = Rect::new(
                x,
                y,
                (*width as f32).max(1.),
                (*height as f32).max(1.) + LINE_SELECTOR_HEIGHT,
            );
            let inside = item.outer.inset();
            let selector_height = inside.h.min(LINE_SELECTOR_HEIGHT);
            item.body = Rect::new(inside.x, inside.y, inside.w, inside.h - selector_height);
            item.value = Some(Rect::new(
                inside.x,
                item.body.bottom(),
                inside.w,
                selector_height,
            ));
        }
    }
}

fn slider_rects(
    x: f32,
    y: f32,
    orientation: BsbOrientation,
    length: i64,
    display: bool,
) -> SliderRects {
    let length = (length as f32).max(45.);
    let (body, panel) = match orientation {
        BsbOrientation::Horizontal => (
            Rect::new(x, y, length, SLIDER_HEIGHT),
            Rect::new(x + length, y, SLIDER_WIDTH, SLIDER_HEIGHT),
        ),
        BsbOrientation::Vertical => (
            Rect::new(x, y, SLIDER_WIDTH, length),
            Rect::new(x, y + length, SLIDER_WIDTH, SLIDER_HEIGHT),
        ),
    };
    let outer = if display {
        Rect::new(x, y, panel.right() - x, panel.bottom() - y)
    } else {
        body
    };
    SliderRects {
        outer,
        body,
        value: display.then_some(panel),
    }
}
