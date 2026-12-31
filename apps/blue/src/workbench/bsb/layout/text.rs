//! Match BSB caption metrics and the Swing markup used by authored interfaces.
use blue_data::project::BsbFont;
use gpui_kit::{Font, TextRun, WindowTextSystem, font, px};
use std::borrow::Cow;

#[derive(Clone, Debug)]
pub(in super::super) struct TextLine {
    pub(in super::super) runs: Vec<LabelRun>,
    pub(in super::super) width: f32,
    layout_width: f32,
    pub(in super::super) height: f32,
    pub(in super::super) centered: bool,
}

#[derive(Clone, Debug)]
pub(in super::super) struct LabelRun {
    pub(in super::super) text: String,
    pub(in super::super) font: Font,
    pub(in super::super) size: f32,
    pub(in super::super) width: f32,
    pub(in super::super) color: Option<String>,
}

pub(super) struct Measure {
    text: WindowTextSystem,
    fonts: Vec<String>,
    fallback: String,
}

impl Measure {
    pub(super) fn new(text: WindowTextSystem, fallback: &str) -> Self {
        Self {
            fonts: text.all_font_names(),
            text,
            fallback: fallback.to_owned(),
        }
    }

    fn available_family(&self, requested: &str) -> Option<&str> {
        self.fonts
            .iter()
            .find(|font| font.eq_ignore_ascii_case(requested))
            .map(String::as_str)
    }

    pub(super) fn label(&self, source: &str, authored: &BsbFont) -> Vec<TextLine> {
        let base = Style {
            face: authored.name.as_str(),
            markup_faces: None,
            size: (authored.size as f32).max(1.),
            bits: authored.style,
            color: None,
            centered: false,
        };
        let mut lines = vec![TextLine::empty(base.size)];
        let source_html = source.trim_start();
        if let Some(html) = source_html.get(5..).filter(|tail| {
            source_html[..5].eq_ignore_ascii_case("<html")
                && tail.starts_with(|c: char| c == '>' || c.is_ascii_whitespace())
        }) {
            self.html(
                html.split_once('>').map_or("", |(_, body)| body),
                base,
                &mut lines,
            );
        } else {
            self.push(
                &mut lines[0],
                Cow::Owned(source.replace(['\r', '\n'], " ")),
                base,
            );
        }
        if lines.len() > 1 && lines.last().is_some_and(|line| line.runs.is_empty()) {
            lines.pop();
        }
        lines
    }

    fn html<'a>(&self, mut source: &'a str, base: Style<'a>, lines: &mut Vec<TextLine>) {
        let mut stack = Vec::new();
        let mut style = base;
        while let Some((before, markup)) = source.split_once('<') {
            self.push(lines.last_mut().unwrap(), decode_entities(before), style);
            let Some((tag, after)) = markup.split_once('>') else {
                source = &source[before.len()..];
                break;
            };
            source = after;
            let tag = tag.trim().trim_end_matches('/').trim_end();
            let (name, attrs) = tag.split_at(tag.find(char::is_whitespace).unwrap_or(tag.len()));
            let name = name.to_ascii_lowercase();
            let closing = name.starts_with('/');
            let name = name.trim_start_matches('/');
            if name == "br" {
                lines.push(TextLine::empty(style.size));
                continue;
            }
            if matches!(name, "p" | "div" | "center") && !lines.last().unwrap().runs.is_empty() {
                lines.push(TextLine::empty(style.size));
            }
            if closing {
                if let Some(position) = stack.iter().rposition(|(tag, _)| tag == name) {
                    style = stack[position].1;
                    stack.truncate(position);
                }
                continue;
            }
            let mut next = style;
            match name {
                "b" | "strong" => next.bits |= 1,
                "i" | "em" => next.bits |= 2,
                "center" => next.centered = true,
                "font" => {
                    next.size = attribute(attrs, "size")
                        .and_then(swing_size)
                        .unwrap_or(next.size);
                    next.markup_faces = attribute(attrs, "face").or(next.markup_faces);
                    next.color = attribute(attrs, "color").or(next.color);
                }
                _ => continue,
            }
            stack.push((name.to_owned(), style));
            style = next;
        }
        self.push(lines.last_mut().unwrap(), decode_entities(source), style);
    }

    fn push(&self, line: &mut TextLine, text: Cow<'_, str>, style: Style<'_>) {
        if text.is_empty() {
            return;
        }
        let text = text.replace(['\r', '\n'], " ");
        // An authored font is one family. Swing markup can override it
        // with a comma-separated list, as in the Electron label renderer.
        let family = match style.markup_faces {
            Some(faces) => faces
                .split(',')
                .find_map(|face| self.available_family(face.trim().trim_matches(['"', '\'']))),
            None => self.available_family(style.face),
        };
        let font = styled_font(family.unwrap_or(&self.fallback), style.bits);
        let measure = |font: &Font| {
            let run = TextRun {
                len: text.len(),
                font: font.clone(),
                ..Default::default()
            };
            f32::from(
                self.text
                    .layout_line(text.clone(), px(style.size), &[run], None)
                    .width,
            )
        };
        let width = measure(&font);
        let mut layout_width = width;
        // Keep a missing face's Canvas reservation (Arial on macOS)
        // out of the actual painted advances and centering.
        if family.is_none()
            && let Some(canvas) = self.available_family("Arial")
            && canvas != self.fallback
        {
            layout_width = layout_width.max(measure(&styled_font(canvas, style.bits)));
        }
        line.height = line.height.max(line_height(style.size));
        line.width += width;
        line.layout_width += layout_width;
        line.centered |= style.centered;
        line.runs.push(LabelRun {
            text,
            font,
            size: style.size,
            width,
            color: style.color.map(str::to_owned),
        });
    }
}

impl TextLine {
    fn empty(size: f32) -> Self {
        Self {
            runs: Vec::new(),
            width: 0.,
            layout_width: 0.,
            height: line_height(size),
            centered: false,
        }
    }
}

#[derive(Clone, Copy)]
struct Style<'a> {
    face: &'a str,
    markup_faces: Option<&'a str>,
    size: f32,
    bits: i64,
    color: Option<&'a str>,
    centered: bool,
}

fn styled_font(family: &str, bits: i64) -> Font {
    let mut resolved = font(family.to_owned());
    if bits & 1 != 0 {
        resolved = resolved.bold();
    }
    if bits & 2 != 0 {
        resolved = resolved.italic();
    }
    resolved
}

fn line_height(size: f32) -> f32 {
    (size * 1.25).ceil().max(16.)
}

pub(super) fn roboto(size: f32) -> BsbFont {
    BsbFont {
        name: "Roboto".into(),
        size: f64::from(size),
        style: 0,
    }
}

pub(super) fn text_size(lines: &[TextLine]) -> (f32, f32) {
    let width = lines
        .iter()
        .fold(0_f32, |width, line| width.max(line.layout_width));
    (width.ceil(), lines.iter().map(|line| line.height).sum())
}

fn swing_size(value: &str) -> Option<f32> {
    let number: i64 = value.trim().parse().ok()?;
    // Swing resolves relative sizes from slot four.
    let slot = if value.trim().starts_with(['+', '-']) {
        number.saturating_add(4)
    } else {
        number
    };
    Some([8., 10., 12., 14., 18., 24., 36.][slot.clamp(1, 7) as usize - 1])
}

fn attribute<'a>(mut attrs: &'a str, key: &str) -> Option<&'a str> {
    while !attrs.trim_start().is_empty() {
        attrs = attrs.trim_start();
        let end = attrs
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(attrs.len());
        let (name, tail) = attrs.split_at(end);
        let Some(value) = tail.trim_start().strip_prefix('=') else {
            attrs = tail;
            continue;
        };
        let value = value.trim_start();
        let (value, rest) = if let Some(open) = value.strip_prefix('"') {
            open.split_once('"')?
        } else if let Some(open) = value.strip_prefix('\'') {
            open.split_once('\'')?
        } else {
            value.split_at(value.find(char::is_whitespace).unwrap_or(value.len()))
        };
        if name.eq_ignore_ascii_case(key) {
            return Some(value);
        }
        attrs = rest;
    }
    None
}

fn decode_entities(source: &str) -> Cow<'_, str> {
    if !source.contains('&') {
        return Cow::Borrowed(source);
    }
    let mut result = String::new();
    let mut remaining = source;
    while let Some((head, tail)) = remaining.split_once('&') {
        result.push_str(head);
        let entity = tail
            .char_indices()
            .take(17)
            .find_map(|(index, ch)| (ch == ';').then(|| (&tail[..index], &tail[index + 1..])));
        if let Some((value, rest)) = entity.and_then(|(entity, rest)| {
            let value = match entity.to_ascii_lowercase().as_str() {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                value => {
                    let codepoint = if let Some(hex) = value.strip_prefix("#x") {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        value
                            .strip_prefix('#')
                            .and_then(|decimal| decimal.parse().ok())
                    };
                    codepoint.and_then(char::from_u32)
                }
            };
            value.map(|value| (value, rest))
        }) {
            result.push(value);
            remaining = rest;
        } else {
            result.push('&');
            remaining = tail;
        }
    }
    result.push_str(remaining);
    Cow::Owned(result)
}
