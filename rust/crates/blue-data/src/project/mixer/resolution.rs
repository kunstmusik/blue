//! Exact decimal quantization for ordinary mixer control ranges. Use the
//! binary64 mantissa directly to avoid double rounding at grid boundaries.
use super::{Element, Result};

#[derive(Clone, Debug)]
pub(in crate::project) struct Resolution {
    pub text: String,
    pub value: f64,
    units: i128,
    scale: u32,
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
        let mut text = String::from("-1");
        if node.attr("resolution").is_some() {
            let value = node.attr_number("resolution")?;
            let rounded = scaled(value, 5, false)
                .ok_or_else(|| node.unsupported("legacy control resolution"))?;
            text = super::super::xml::number(rounded as f64 / 100000.0);
        }
        if let Some(exact) = node.attr("bdresolution") {
            text = exact.into();
        }
        Self::parse(node, &text)
    }
    pub fn for_slider(node: &Element) -> Result<Self> {
        if let Some(value) = node.one("bdresolution") {
            if node.one("resolution").is_some() {
                return Err(node.unsupported("competing slider resolutions"));
            }
            return Self::parse(value, value.text()?);
        }
        if let Some(legacy) = node.one("resolution") {
            let raw = legacy.number()?;
            let rounded = scaled(raw, 5, false)
                .ok_or_else(|| legacy.unsupported("legacy slider resolution"))?;
            return Self::parse(
                legacy,
                &super::super::xml::number(rounded as f64 / 100000.0),
            );
        }
        Self::parse(node, "0.1")
    }
    fn parse(node: &Element, text: &str) -> Result<Self> {
        // BigDecimal preserves scale, including significant trailing zeroes.
        let invalid = || node.unsupported("decimal resolution outside supported scale");
        let value = text.parse::<f64>().map_err(|_| invalid())?;
        let unsigned = text.trim_start_matches(['-', '+']);
        let (digits, exp) = if let Some((digits, e)) = unsigned.split_once(['e', 'E']) {
            (digits, e.parse::<i32>().map_err(|_| invalid())?)
        } else {
            (unsigned, 0)
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if !value.is_finite()
            || whole.len() + fraction.len() > 30
            || !digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Err(invalid());
        }
        let scale = (fraction.len() as i32)
            .checked_sub(exp)
            .filter(|s| (0..=15).contains(s))
            .ok_or_else(invalid)? as u32;
        let unsigned_units = format!("{whole}{fraction}")
            .parse::<i128>()
            .map_err(|_| invalid())?;
        let units = if value < 0.0 {
            -unsigned_units
        } else {
            unsigned_units
        };
        let digits = units.abs().to_string();
        let adjusted = digits.len() as i32 - scale as i32 - 1;
        let sign = if units < 0 { "-" } else { "" };
        let canonical = if adjusted < -6 {
            let tail = if digits.len() > 1 {
                format!(".{}", &digits[1..])
            } else {
                String::new()
            };
            format!("{sign}{}{tail}E{adjusted}", &digits[..1])
        } else if scale == 0 {
            units.to_string()
        } else {
            let scale = scale as usize;
            let width = scale + 1;
            let padded = format!("{unsigned_units:0width$}");
            let (left, right) = padded.split_at(padded.len() - scale);
            format!("{sign}{left}.{right}")
        };
        Ok(Self {
            text: canonical,
            value,
            units,
            scale,
        })
    }
    pub fn quantize(&self, value: f64, floor: bool) -> f64 {
        if self.units <= 0 {
            return value;
        }
        let Some(n) = scaled(value, self.scale, floor) else {
            return value;
        };
        let snapped = n - (n % self.units);
        format!("{snapped}e-{}", self.scale)
            .parse()
            .unwrap_or(value)
    }
}

fn scaled(value: f64, scale: u32, floor: bool) -> Option<i128> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(0);
    }
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 2047) as i32;
    let mantissa = (bits & ((1u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1u64 << 52 };
    let n = i128::from(mantissa) * 5i128.pow(scale);
    let shift = exponent.max(1) - 1023 - 52 + scale as i32;
    if shift >= 0 {
        return n
            .checked_mul(1i128.checked_shl(shift as u32)?)
            .and_then(|m| {
                if value < 0.0 {
                    m.checked_neg()
                } else {
                    Some(m)
                }
            });
    }
    if shift <= -127 {
        return Some(if floor && value < 0.0 { -1 } else { 0 });
    }
    let divisor = 1i128 << (-shift);
    let abs = n / divisor;
    let remainder = n % divisor;
    let round = if floor {
        value < 0.0 && remainder != 0
    } else {
        remainder >= divisor / 2
    };
    let rounded = abs + i128::from(round);
    Some(if value < 0.0 { -rounded } else { rounded })
}

#[cfg(test)]
mod tests {
    use super::scaled;
    #[test]
    fn exact_rounding_at_binary64_boundaries() {
        assert_eq!(scaled(1.005, 2, false), Some(100));
        assert_eq!(scaled(1.125, 2, false), Some(113));
        assert_eq!(scaled(-1.125, 2, true), Some(-113));
        assert_eq!(scaled(-0.1, 1, true), Some(-2));
    }
}
