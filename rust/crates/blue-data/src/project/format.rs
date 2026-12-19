//! Numeric spellings used by Blue score and tempo statements. Mirrors
//! packages/blue-data/src/utilities/number-format.ts (MIT).
use super::xml::number;

pub(super) fn is_ecmascript_whitespace(character: char) -> bool {
    character == '\u{feff}' || (character.is_whitespace() && character != '\u{85}')
}

/// Integral starts and tempos include a decimal. Normalize negative zero and
/// retain the JS exponent threshold used by formatJavaDouble.
pub(super) fn java_double(value: f64) -> String {
    if value == 0.0 {
        return "0.0".into();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{value:.1}");
    }
    let text = number(value);
    if value.fract() != 0.0
        && let Some((mantissa, exponent)) = text.split_once('e')
    {
        let suffix = if mantissa.contains('.') { "" } else { ".0" };
        return format!("{mantissa}{suffix}E{exponent}");
    }
    text
}

/// Blue durations have at most ten fractional digits, no exponent, and
/// half-expand rounding of the shortest decimal (Intl.NumberFormat).
pub(super) fn blue_number(value: f64) -> String {
    let text = number(value.abs());
    // Almost all ordinary durations can use the shortest representation as is.
    if value >= 0.0
        && !text.contains('e')
        && text
            .split_once('.')
            .is_none_or(|(_, fraction)| fraction.len() <= 10)
    {
        return text;
    }
    let (mantissa, exponent) = match text.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().expect("numeric exponent")),
        None => (text.as_str(), 0),
    };
    let point = mantissa.find('.').unwrap_or(mantissa.len()) as i32 + exponent;
    let mut digits = mantissa.replace('.', "");
    let split = if point <= 0 {
        digits.insert_str(0, &"0".repeat((1 - point) as usize));
        1
    } else {
        point as usize
    };
    let mut digits = digits.into_bytes();
    if digits.len() < split {
        digits.resize(split, b'0');
    }
    let mut decimal = split;
    if digits.get(split + 10).is_some_and(|d| *d >= b'5') {
        let mut i = split + 10;
        while i > 0 && digits[i - 1] == b'9' {
            i -= 1;
            digits[i] = b'0';
        }
        if i > 0 {
            digits[i - 1] += 1;
        } else {
            digits.insert(0, b'1');
            decimal += 1;
        }
    }
    digits.truncate(decimal + 10);
    while digits.len() > decimal && digits.last() == Some(&b'0') {
        digits.pop();
    }
    if digits.len() > decimal {
        digits.insert(decimal, b'.');
    }
    if value < 0.0 {
        digits.insert(0, b'-');
    }
    String::from_utf8(digits).expect("decimal digits")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_start_and_duration_formats() {
        assert_eq!(java_double(-0.0), "0.0");
        assert_eq!(java_double(60.0), "60.0");
        assert_eq!(java_double(1e-7), "1.0E-7");
        assert_eq!(java_double(1.25e-8), "1.25E-8");
        assert_eq!(blue_number(2.0), "2");
        assert_eq!(blue_number(1.0 / 3.0), "0.3333333333");
        assert_eq!(blue_number(1.99999999995), "2");
        assert_eq!(blue_number(9.99999999995), "10");
        assert_eq!(blue_number(5e-11), "0.0000000001");
        assert_eq!(blue_number(-1.25e-7), "-0.000000125");
        assert_eq!(blue_number(1e21), "1000000000000000000000");
    }
}
