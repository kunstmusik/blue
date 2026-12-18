//! Legacy BSBLabel stored Swing markup in a text field. Follow the size
//! rules from SwingHTMLFontParser and the case-insensitive TS reader.
//! No HTML is rendered and no external content is resolved.
use super::{Element, Font, Result, Settings};

pub(super) fn read(node: &Element) -> Result<Settings> {
    let text = node.string_or("label", "")?;
    if node.attr("version") == Some("2") {
        return Ok(Settings::Label(text, Font::read(node)?));
    }
    let (plain, font, has_size) = swing(&text);
    if node.one("font").is_some() {
        if text != plain || has_size {
            return Err(node.unsupported("legacy label markup with a competing font"));
        }
        return Ok(Settings::Label(plain, Font::read(node)?));
    }
    Ok(Settings::Label(plain, font))
}

fn size_index(raw: &str) -> usize {
    // Like the TS parseInt reader, use the leading signed decimal integer.
    let trimmed = raw.trim_start();
    let digits = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return 0;
    }
    let value = digits[..end].parse::<i32>().unwrap_or(10).min(10);
    match raw.as_bytes().first() {
        Some(b'+') => (3 + value).min(6) as usize,
        Some(b'-') => (3 - value).max(0) as usize,
        _ if trimmed.starts_with('-') => 0,
        _ => (value - 1).clamp(0, 6) as usize,
    }
}

pub(super) fn swing(text: &str) -> (String, Font, bool) {
    let lower = text.to_ascii_lowercase();
    let size = lower.match_indices("size").find_map(|(offset, _)| {
        let value = lower[offset + 4..]
            .trim_start()
            .strip_prefix('=')?
            .trim_start()
            .strip_prefix(['\'', '"'])?;
        Some(&value[..value.find(['\'', '"'])?])
    });
    let index = size.map_or(2, size_index);
    let font = Font {
        name: "Roboto".into(),
        size: [8., 10., 12., 14., 18., 24., 36.][index],
        style: i64::from(index > 2 || lower.contains("<b>")),
    };
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((left, tag)) = rest.split_once('<') {
        let Some((_, right)) = tag.split_once('>') else {
            break;
        };
        plain.push_str(left);
        rest = right;
    }
    plain.push_str(rest);
    // ASCII case folding preserves byte offsets, including around Unicode text.
    if plain.contains('&') {
        let mut result = String::with_capacity(plain.len());
        let mut start = 0;
        for (offset, _) in plain.to_ascii_lowercase().match_indices("&nbsp;") {
            result.push_str(&plain[start..offset]);
            result.push(' ');
            start = offset + 6;
        }
        result.push_str(&plain[start..]);
        plain = result;
    }
    (plain, font, size.is_some())
}
