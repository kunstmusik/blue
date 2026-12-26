//! Rotated Body labels for Blue's fixed Latin panel names.
use crate::style::TextRole;
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder};

pub(super) const WIDTH: f32 = TextRole::Body.line_height();
const SIZE: f32 = TextRole::Body.size();

pub(super) struct Label {
    pub svg: String,
    pub length: f32,
}

impl Label {
    pub fn height(&self) -> f32 {
        (self.length + 22.).max(108.)
    }

    // The SVG renderer cannot see GPUI's registered Roboto faces. Use the
    // bundled weight above 600 (no Semibold file), with the same advances
    // for layout and painting. GPUI scales and caches the monochrome mask.
    pub fn new(text: &str, left: bool) -> Self {
        let font = Face::parse(include_bytes!("../../../assets/fonts/Roboto-Bold.ttf"), 0)
            .expect("bundled Roboto Bold");
        let scale = SIZE / f32::from(font.units_per_em());
        let spacing = SIZE * 0.16;
        let mut advance = 0.;
        let mut paths = String::new();
        for ch in text.chars().map(|c| c.to_ascii_uppercase()) {
            let glyph = font.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
            let mut path = Path(String::new());
            if font.outline_glyph(glyph, &mut path).is_some() {
                write!(
                    paths,
                    r#"<path transform="translate({advance} 0) scale({scale} -{scale})" d="{}"/>"#,
                    path.0
                )
                .unwrap();
            }
            advance += f32::from(font.glyph_hor_advance(glyph).unwrap_or(font.units_per_em()))
                * scale
                + spacing;
        }
        let length = (advance - spacing).ceil() + 2.;
        let cap = f32::from(font.capital_height().unwrap_or(font.ascender())) * scale;
        let baseline = (WIDTH + cap) / 2.;
        let (x, y, angle) = if left {
            (WIDTH - baseline, 1., 90)
        } else {
            (baseline, length - 1., -90)
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{length}"><g transform="translate({x} {y}) rotate({angle})">{paths}</g></svg>"#
        );
        Self { svg, length }
    }
}

struct Path(String);

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        write!(self.0, "M{x} {y}").unwrap();
    }
    fn line_to(&mut self, x: f32, y: f32) {
        write!(self.0, "L{x} {y}").unwrap();
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        write!(self.0, "Q{a} {b} {x} {y}").unwrap();
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        write!(self.0, "C{a} {b} {c} {d} {x} {y}").unwrap();
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn measured_advances_and_opposite_rotations(cx: &mut TestAppContext) {
        assert_eq!(Label::new("Output", true).height(), 108.);
        let long = Label::new("Project Properties", true);
        assert!(long.height() > 108. && long.height() >= long.length + 22.);
        assert!(Label::new("WWW", true).length > Label::new("iii", true).length);

        let renderer = cx.read(|cx| cx.svg_renderer());
        for scale in [1., 2.] {
            for left in [true, false] {
                let label = Label::new("L", left);
                let image = renderer
                    .render_single_frame(label.svg.as_bytes(), scale)
                    .unwrap();
                let width = i32::from(image.size(0).width) as usize;
                let rows: Vec<_> = image
                    .as_bytes(0)
                    .unwrap()
                    .chunks_exact(width * 4)
                    .map(|row| {
                        row.as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|pixel| pixel[3] > 128)
                            .count()
                    })
                    .filter(|ink| *ink > 0)
                    .collect();
                // The upright stroke of L runs across the top when rotated clockwise.
                assert!(rows.len() >= 4);
                assert_eq!(rows[1] > rows[rows.len() - 2], left);
            }
        }
    }
}
