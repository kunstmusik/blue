//! Exact decimal quantization for ordinary mixer control ranges. Use the
//! binary64 mantissa directly to avoid double rounding at grid boundaries.
use super::{Element, Result};

#[derive(Clone, Debug)]
pub(in crate::project) struct Resolution {
    pub text: String,
    pub value: f64,
    units: i128,
    scale: i32,
}

impl Default for Resolution {
    fn default() -> Self {
        Self {
            text: "-1".into(),
            value: -1.0,
            units: -1,
            scale: 0,
        }
    }
}

impl Resolution {
    pub fn unit() -> Self {
        Self {
            text: "1".into(),
            value: 1.,
            units: 1,
            scale: 0,
        }
    }
    pub fn read(node: &Element) -> Result<Self> {
        let legacy = if node.attr("resolution").is_some() {
            Some(
                scaled(node.attr_number("resolution")?, 5, false)
                    .ok_or_else(|| node.unsupported("legacy control resolution"))?,
            )
        } else {
            None
        };
        if let Some(exact) = node.attr("bdresolution") {
            return Self::parse(node, exact);
        }
        match legacy {
            None => Ok(Self::default()),
            Some(rounded) => Self::stripped_legacy(node, rounded),
        }
    }
    // Java strips trailing zeros after rounding to five places. Keeping
    // the resulting negative scale matters when interpolating coarse steps.
    fn stripped_legacy(node: &Element, rounded: i128) -> Result<Self> {
        if rounded == 0 {
            return Self::parse(node, "0");
        }
        let digits = rounded.to_string();
        let significant = digits.trim_end_matches('0');
        let exponent = (digits.len() - significant.len()) as i32 - 5;
        Self::parse(node, &format!("{significant}e{exponent}"))
    }
    pub fn for_slider(node: &Element) -> Result<Self> {
        if let Some(value) = node.one("bdresolution") {
            if node.one("resolution").is_some() {
                return Err(node.unsupported("competing slider resolutions"));
            }
            return Self::parse(value, value.text()?);
        }
        Self::legacy_slider(node)
    }
    pub fn for_bank_slider(node: &Element) -> Result<Self> {
        let legacy = node
            .one("resolution")
            .map(Self::rounded_legacy_slider)
            .transpose()?;
        if let Some(exact) = node.one("bdresolution") {
            let text = exact.text()?;
            if let Some(message) = decimal_syntax_error(text) {
                return Err(node.issue(
                    "value",
                    Some("bdresolution"),
                    None,
                    &message,
                    "Supply supported, unambiguous widget data.",
                ));
            }
            return Self::parse(exact, text);
        }
        match legacy {
            None => Self::parse(node, "0.1"),
            Some(rounded) => Self::stripped_legacy(node, rounded),
        }
    }
    fn legacy_slider(node: &Element) -> Result<Self> {
        match node.one("resolution") {
            Some(legacy) => Self::parse_legacy_slider(legacy),
            None => Self::parse(node, "0.1"),
        }
    }
    fn parse_legacy_slider(legacy: &Element) -> Result<Self> {
        let rounded = Self::rounded_legacy_slider(legacy)?;
        Self::parse(
            legacy,
            &super::super::xml::number(rounded as f64 / 100000.0),
        )
    }
    fn rounded_legacy_slider(legacy: &Element) -> Result<i128> {
        scaled(legacy.number()?, 5, false)
            .ok_or_else(|| legacy.unsupported("legacy slider resolution"))
    }
    fn parse(node: &Element, text: &str) -> Result<Self> {
        Self::decimal(text)
            .ok_or_else(|| node.unsupported("decimal resolution outside supported scale"))
    }

    pub(in crate::project) fn decimal(text: &str) -> Option<Self> {
        // BigDecimal preserves scale, including significant trailing zeroes.
        let value = text.parse::<f64>().ok()?;
        let unsigned = text.trim_start_matches(['-', '+']);
        let (digits, exp) = if let Some((digits, e)) = unsigned.split_once(['e', 'E']) {
            (digits, e.parse::<i32>().ok()?)
        } else {
            (unsigned, 0)
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if !value.is_finite()
            || whole.len() + fraction.len() > 30
            || !digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return None;
        }
        let scale = (fraction.len() as i32)
            .checked_sub(exp)
            .filter(|s| (-15..=15).contains(s))?;
        let unsigned_units = format!("{whole}{fraction}").parse::<i128>().ok()?;
        let units = if value < 0.0 {
            -unsigned_units
        } else {
            unsigned_units
        };
        let digits = units.abs().to_string();
        let adjusted = digits.len() as i32 - scale - 1;
        let sign = if units < 0 { "-" } else { "" };
        let canonical = if scale < 0 || adjusted < -6 {
            let tail = if digits.len() > 1 {
                format!(".{}", &digits[1..])
            } else {
                String::new()
            };
            format!("{sign}{}{tail}E{adjusted:+}", &digits[..1])
        } else if scale == 0 {
            units.to_string()
        } else {
            let scale = scale as usize;
            let width = scale + 1;
            let padded = format!("{unsigned_units:0width$}");
            let (left, right) = padded.split_at(padded.len() - scale);
            format!("{sign}{left}.{right}")
        };
        Some(Self {
            text: canonical,
            value,
            units,
            scale,
        })
    }
    /// Nearest step for a nonnegative offset from the authoring minimum.
    /// Match Electron's quotient before rounding, including 0.15 / 0.3.
    /// Convert the integer step back through the exact XML decimal units.
    pub fn nearest_step(&self, offset: f64) -> Option<f64> {
        if self.units <= 0 {
            return offset.is_finite().then_some(offset);
        }
        let steps = (offset / self.value).round();
        if !steps.is_finite() || steps < 0. || steps >= i128::MAX as f64 {
            return None;
        }
        let snapped = (steps as i128).checked_mul(self.units)?;
        format!("{snapped}e{}", -self.scale).parse().ok()
    }

    pub fn normalize_line_value(&self, value: f64, min: f64, max: f64) -> f64 {
        let value = value.clamp(min, max);
        if self.value > 0.0 && value > min && value < max {
            self.quantize(value - min, false) + min
        } else {
            value
        }
    }

    pub fn quantize(&self, value: f64, floor: bool) -> f64 {
        self.checked_quantize(value, floor).unwrap_or(value)
    }

    pub fn checked_quantize(&self, value: f64, floor: bool) -> Option<f64> {
        if self.units <= 0 {
            return value.is_finite().then_some(value);
        }
        let n = scaled(value, self.scale, floor)?;
        let snapped = n - (n % self.units);
        format!("{snapped}e{}", -self.scale).parse().ok()
    }
}

fn decimal_syntax_error(text: &str) -> Option<String> {
    if text.is_empty() {
        return Some("decimal text is empty".into());
    }
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let mut chars = unsigned.chars().peekable();
    let mut saw_digit = false;
    let mut saw_point = false;
    while let Some(c) = chars.peek().copied() {
        if c.is_ascii_digit() {
            saw_digit = true;
        } else if c == '.' && !saw_point {
            saw_point = true;
        } else {
            break;
        }
        chars.next();
    }
    if !saw_digit {
        return Some("no digits in decimal text".into());
    }
    let exponent = chars.next()?;
    if !matches!(exponent, 'e' | 'E') {
        return Some(format!("unexpected character '{exponent}' in decimal text"));
    }
    if matches!(chars.peek(), Some('+' | '-')) {
        chars.next();
    }
    if chars.peek().is_none() {
        return Some("decimal exponent has no digits".into());
    }
    chars
        .find(|c| !c.is_ascii_digit())
        .map(|c| format!("unexpected character '{c}' in decimal exponent"))
}

fn scaled(value: f64, scale: i32, floor: bool) -> Option<i128> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(0);
    }
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 2047) as i32;
    let mantissa = (bits & ((1u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1u64 << 52 };
    let mut numerator = i128::from(mantissa) * 5i128.pow(scale.max(0) as u32);
    let mut divisor = 5i128.pow((-scale).max(0) as u32);
    let shift = exponent.max(1) - 1023 - 52 + scale;
    if shift >= 0 {
        let factor = 1i128
            .checked_shl(shift as u32)
            .filter(|factor| *factor > 0)?;
        numerator = numerator.checked_mul(factor)?;
    } else {
        let factor = 1i128
            .checked_shl((-shift) as u32)
            .filter(|factor| *factor > 0);
        let Some(shifted) = factor.and_then(|factor| divisor.checked_mul(factor)) else {
            return Some(if floor && value < 0.0 { -1 } else { 0 });
        };
        divisor = shifted;
    }
    let abs = numerator / divisor;
    let remainder = numerator % divisor;
    let round = if floor {
        value < 0.0 && remainder != 0
    } else {
        remainder >= divisor / 2 + divisor % 2
    };
    let rounded = abs + i128::from(round);
    Some(if value < 0.0 { -rounded } else { rounded })
}

#[cfg(test)]
mod tests {
    use super::{Element, Resolution, scaled};
    use crate::project::mixer::{Parameter, Writer};
    #[test]
    fn exact_rounding_at_binary64_boundaries() {
        assert_eq!(scaled(1.005, 2, false), Some(100));
        assert_eq!(scaled(1.125, 2, false), Some(113));
        assert_eq!(scaled(-1.125, 2, true), Some(-113));
        assert_eq!(scaled(-0.1, 1, true), Some(-2));
    }

    #[test]
    fn coarse_legacy_steps_keep_their_scale_between_authored_points() {
        for (attribute, expected, midpoint) in
            [("resolution", "1E+1", -100.), ("bdresolution", "10", -90.)]
        {
            let input = format!(
                r#"<parameter uniqueId="gain" name="Volume" label="dB"
                min="-96" max="12" enabled="true" {attribute}="10">
                <points><point time="0" value="-96"/><point time="2" value="-86"/></points>
                </parameter>"#
            );
            let parameter = Parameter::read(&Element::parse(&input).unwrap(), "").unwrap();
            assert_eq!(parameter.automation.value_at(1.), midpoint);
            let mut writer = Writer::default();
            parameter.write(&mut writer);
            let saved = writer.finish();
            assert_eq!(
                saved
                    .matches(&format!(r#"bdresolution="{expected}""#))
                    .count(),
                2
            );
            let reloaded = Parameter::read(&Element::parse(&saved).unwrap(), "").unwrap();
            assert_eq!(reloaded.automation.value_at(1.), midpoint);
        }
    }

    #[test]
    fn coarse_bank_resolution_round_trips_as_a_parameter() {
        let legacy = Element::parse("<bsbObject><resolution>10</resolution></bsbObject>").unwrap();
        let coarse = Resolution::for_bank_slider(&legacy).unwrap();
        assert_eq!(coarse.text, "1E+1");
        assert_eq!(coarse.quantize(17.0, false), 20.0);
        assert_eq!(
            coarse.quantize(f64::from_bits(5.0f64.to_bits() - 1), false),
            0.0
        );
        assert_eq!(coarse.quantize(5.0, false), 10.0);
        assert_eq!(coarse.quantize(-0.1, true), -10.0);

        let param = Parameter::from_control(
            "bank-param".into(),
            "bank_0".into(),
            0.0,
            100.0,
            coarse.quantize(17.0, false),
            coarse,
        );
        let mut writer = Writer::default();
        param.write(&mut writer);
        let xml = writer.finish();
        assert!(xml.contains(r#"bdresolution="1E+1""#));
        let node = Element::parse(&xml).unwrap();
        let reloaded = Parameter::read(&node, "").unwrap();
        assert_eq!(reloaded.automation.fixed, 20.0);
        assert_eq!(reloaded.automation.resolution(), 10.0);
        let mut writer = Writer::default();
        reloaded.write(&mut writer);
        assert_eq!(writer.finish(), xml);

        let exact =
            Element::parse("<bsbObject><bdresolution>10</bdresolution></bsbObject>").unwrap();
        let exact = Resolution::for_bank_slider(&exact).unwrap();
        assert_eq!(exact.text, "10");
        assert_eq!(exact.quantize(17.0, false), 10.0);
    }
}
