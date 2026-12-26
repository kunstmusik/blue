// Counting rules: SMPTE ST 12-1:2014 §§4.9, 5.2.1–5.2.2.
// https://pub.smpte.org/latest/st12-1/st0012-1-2014.pdf
// Derivation and reference vectors: specs/115-smpte-timecode/public-calculation-basis.md.
// Boundary rounding follows packages/blue-data/src/time/smpte-timecode.ts.

use super::SnapMode;

// Match the TypeScript bound, which keeps frame indices multiplied by 1001 exact.
pub(crate) const MAX_FRAME: u64 = ((1_u64 << f64::MANTISSA_DIGITS) - 1) / 1001;

pub(crate) fn physical_rate(rate: f64) -> (f64, f64) {
    match rate {
        23.976 => (24_000., 1001.),
        29.97 => (30_000., 1001.),
        59.94 => (60_000., 1001.),
        _ => (rate, 1.),
    }
}

fn frame_floor(coordinate: f64) -> f64 {
    let nearest = coordinate.round();
    let tolerance = 8.0 * f64::EPSILON * coordinate.max(1.0);
    if (coordinate - nearest).abs() <= tolerance {
        nearest
    } else {
        coordinate.floor()
    }
}

/// Finds a physical frame for an already validated project rate.
pub(crate) fn snap_smpte_frame_seconds(seconds: f64, rate: f64, mode: SnapMode) -> Option<f64> {
    if !seconds.is_finite() || seconds < 0. {
        return None;
    }
    let (numerator, denominator) = physical_rate(rate);
    let coordinate = seconds * numerator / denominator;
    let frame = match mode {
        SnapMode::Nearest => coordinate.round(),
        SnapMode::Floor => frame_floor(coordinate),
    };
    (frame <= MAX_FRAME as f64).then(|| frame * denominator / numerator)
}

/// Formats elapsed seconds as SMPTE timecode with unwrapped hours.
///
/// Non-drop rates are `23.976`, `24`, `25`, `29.97`, `30`, `50`, `59.94`, and
/// `60`. Use `29.97df` or `59.94df` for drop-frame numbering with a semicolon
/// before the frame field. Fractional rates use the exact physical frame rate.
/// The label identifies the containing frame, with tolerance for floating-point
/// error at frame boundaries.
///
/// # Errors
///
/// Returns an error for unsupported rate tokens, negative or non-finite seconds,
/// or frame indices above 8,998,201,053,687.
pub fn format_smpte(seconds: f64, rate: &str) -> Result<String, &'static str> {
    let (nominal, rate, omitted_per_minute) = rate_parameters(rate)?;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("SMPTE seconds must be finite and nonnegative");
    }

    let (numerator, denominator) = physical_rate(rate);
    let frame = frame_floor(seconds * numerator / denominator);
    if frame > MAX_FRAME as f64 {
        return Err("SMPTE frame index is too large");
    }

    let frame = frame as u64;
    let (label, separator) = if omitted_per_minute == 0 {
        (frame, ':')
    } else {
        let full_minute = 60 * nominal;
        let short_minute = full_minute - omitted_per_minute;
        let block = full_minute + 9 * short_minute;
        let remainder = frame % block;
        // The first minute has all its labels. Each following minute starts
        // after the omitted labels, so count its omissions at its first frame.
        let short_minutes = remainder.saturating_sub(omitted_per_minute) / short_minute;
        let omitted = (9 * (frame / block) + short_minutes) * omitted_per_minute;
        (frame + omitted, ';')
    };

    let total_seconds = label / nominal;
    let hours = total_seconds / 3600;
    let minutes = total_seconds / 60 % 60;
    let seconds = total_seconds % 60;
    let frames = label % nominal;
    Ok(format!(
        "{hours:02}:{minutes:02}:{seconds:02}{separator}{frames:02}"
    ))
}

fn rate_parameters(rate: &str) -> Result<(u64, f64, u64), &'static str> {
    Ok(match rate {
        "23.976" => (24, 23.976, 0),
        "24" => (24, 24., 0),
        "25" => (25, 25., 0),
        "29.97" => (30, 29.97, 0),
        "29.97df" => (30, 29.97, 2),
        "30" => (30, 30., 0),
        "50" => (50, 50., 0),
        "59.94" => (60, 59.94, 0),
        "59.94df" => (60, 59.94, 4),
        "60" => (60, 60., 0),
        _ => return Err("Unsupported SMPTE rate"),
    })
}

// Interpret an authored physical frame using the same validated rates and
// omitted labels as the formatter. Bound integer arithmetic before conversion.
pub(crate) fn parse_smpte(text: &str, rate: &str) -> Result<f64, &'static str> {
    let (nominal, rate, omitted) = rate_parameters(rate)?;
    let invalid = "Invalid SMPTE timecode";
    let read_field = |text: &str, max_digits: usize| -> Result<u64, &'static str> {
        if text.len() > max_digits || !text.bytes().all(|ch| ch.is_ascii_digit()) {
            return Err(invalid);
        }
        text.parse().map_err(|_| invalid)
    };
    let (hours, rest) = text.trim().split_once(':').ok_or(invalid)?;
    let (minutes, rest) = rest.split_once(':').ok_or(invalid)?;
    let separator = if omitted == 0 { ':' } else { ';' };
    let (seconds, frames) = rest.split_once(separator).ok_or(invalid)?;
    let hours = read_field(hours, 20)?;
    let minutes = read_field(minutes, 2)?;
    let seconds = read_field(seconds, 2)?;
    let frames = read_field(frames, 2)?;
    if minutes > 59
        || seconds > 59
        || frames >= nominal
        || (minutes % 10 != 0 && seconds == 0 && frames < omitted)
    {
        return Err(invalid);
    }
    let total_minutes = hours
        .checked_mul(60)
        .and_then(|minutes_before| minutes_before.checked_add(minutes))
        .ok_or(invalid)?;
    let label = total_minutes
        .checked_mul(60 * nominal)
        .and_then(|minute_labels| minute_labels.checked_add(seconds * nominal + frames))
        .ok_or(invalid)?;
    let frame = label - omitted * (total_minutes - total_minutes / 10);
    if frame > MAX_FRAME {
        return Err("SMPTE frame index is too large");
    }
    let (numerator, denominator) = physical_rate(rate);
    Ok(frame as f64 * denominator / numerator)
}

#[cfg(test)]
mod tests {
    use super::format_smpte;

    #[test]
    fn formats_all_non_drop_rates() {
        for (rate, expected) in [
            ("23.976", "00:00:59:22"),
            ("24", "00:01:00:00"),
            ("25", "00:01:00:00"),
            ("29.97", "00:00:59:28"),
            ("30", "00:01:00:00"),
            ("50", "00:01:00:00"),
            ("59.94", "00:00:59:56"),
            ("60", "00:01:00:00"),
        ] {
            assert_eq!(format_smpte(60.0, rate).unwrap(), expected, "{rate}");
        }
    }

    #[test]
    fn omits_drop_frame_labels_except_at_every_tenth_minute() {
        // Physical frame vectors in the project's SMPTE calculation basis.
        for (rate, numerator, frame, expected) in [
            ("29.97df", 30_000.0, 1799.0, "00:00:59;29"),
            ("29.97df", 30_000.0, 1800.0, "00:01:00;02"),
            ("29.97df", 30_000.0, 17_981.0, "00:09:59;29"),
            ("29.97df", 30_000.0, 17_982.0, "00:10:00;00"),
            ("29.97df", 30_000.0, 107_892.0, "01:00:00;00"),
            ("59.94df", 60_000.0, 3599.0, "00:00:59;59"),
            ("59.94df", 60_000.0, 3600.0, "00:01:00;04"),
            ("59.94df", 60_000.0, 35_963.0, "00:09:59;59"),
            ("59.94df", 60_000.0, 35_964.0, "00:10:00;00"),
            ("59.94df", 60_000.0, 215_784.0, "01:00:00;00"),
        ] {
            let seconds = frame * 1001.0 / numerator;
            assert_eq!(format_smpte(seconds, rate).unwrap(), expected, "{rate}");
        }
    }

    #[test]
    fn assigns_frames_at_and_just_before_a_noninteger_boundary() {
        let frame_start = 1001.0 / 24_000.0;
        assert_eq!(format_smpte(frame_start, "23.976").unwrap(), "00:00:00:01");
        assert_eq!(
            format_smpte(frame_start * (1.0 - 1e-7), "23.976").unwrap(),
            "00:00:00:00"
        );
    }

    #[test]
    fn keeps_elapsed_hours_and_bounds_frame_indices() {
        assert_eq!(format_smpte(90_090.0, "29.97").unwrap(), "25:00:00:00");
        assert_eq!(
            format_smpte(8_998_201_053_687.0 / 24.0, "24").unwrap(),
            "104145845:31:43:15"
        );
        assert!(format_smpte(8_998_201_053_688.0 / 24.0, "24").is_err());
    }

    #[test]
    fn rejects_invalid_inputs() {
        for seconds in [-1.0, f64::NAN, f64::INFINITY, f64::MAX] {
            assert!(format_smpte(seconds, "24").is_err(), "{seconds}");
        }
        for rate in ["30df", "23.976df", "27", "29.97junk"] {
            assert!(format_smpte(0.0, rate).is_err(), "{rate}");
        }
    }
}
