//! Deterministic scale arithmetic shared by Scala import and pitch expansion.
//! Keep stored ratios and generated pitches independent of the host math library.
use std::f64::consts::LN_2;

// The cents exponent is already binary64, matching the division in Blue's
// TypeScript parser. Evaluate 2^exponent without a host-dependent libm call:
// one last-bit difference would change the saved XML and defeat edit no-ops.
pub(super) fn cents_ratio(cents: f64) -> f64 {
    let exponent = cents / 1200.;
    if exponent >= 1024. {
        return f64::INFINITY;
    }
    if exponent <= -1075. {
        return 0.;
    }

    let whole = exponent.round() as i32;
    let fraction = exponent - f64::from(whole);

    // Evaluate exp(fraction * ln(2)) on [-ln(2)/2, ln(2)/2] using the
    // degree-20 Taylor polynomial in Horner form (https://dlmf.nist.gov/4.2.E19).
    // The omitted terms contribute less than 6e-30. Carry the binary64
    // residuals of products, quotients and sums to preserve rounding bits.
    const LN_2_RESIDUAL: f64 = 2.319_046_813_846_299_6e-17;
    let argument = fraction * LN_2;
    let argument_residual = fraction.mul_add(LN_2, -argument) + fraction * LN_2_RESIDUAL;
    let mut significand = 1.;
    let mut residual = 0.;
    for divisor in (1..=20).rev().map(f64::from) {
        let product = argument * significand;
        let product_residual = argument.mul_add(significand, -product)
            + argument * residual
            + argument_residual * significand;
        let term = product / divisor;
        let term_residual = ((-term).mul_add(divisor, product) + product_residual) / divisor;
        significand = 1. + term;
        residual = ((1. - significand) + term) + term_residual;
    }

    ScaledPeriod::normalize(significand, residual, i64::from(whole)).round()
}

pub(super) fn octave_factor(ratio: f64, offset: i64) -> f64 {
    match offset {
        -1 => return ratio.recip(),
        0 => return 1.,
        1 => return ratio,
        _ => {}
    }
    if let Some(exact) = exact_integral_power(ratio, offset) {
        return exact;
    }

    // Squaring is bounded by the bit length of the offset. An octave,
    // degree and transposition each fit i32, so their combined offset times
    // any finite binary64 exponent fits i64.
    let mut exponent = offset.unsigned_abs();
    let mut power = ScaledPeriod::new(1.);
    let mut base = ScaledPeriod::new(ratio);
    while exponent > 1 {
        if exponent & 1 != 0 {
            power = power.multiply(base);
        }
        exponent >>= 1;
        base = base.multiply(base);
    }
    power = power.multiply(base);
    if offset < 0 {
        power = power.reciprocal();
    }
    power.round()
}

fn exact_integral_power(ratio: f64, offset: i64) -> Option<f64> {
    let base = ratio as u32;
    if base == 0 || f64::from(base) != ratio {
        return None;
    }
    let exponent = u32::try_from(offset.unsigned_abs()).ok()?;
    let power = u64::from(base).checked_pow(exponent)?;
    let exact = power as f64;
    if exact as u128 != u128::from(power) {
        return None;
    }
    // Round the reciprocal of the exact power once so CSD pitch is stable
    // across native and WebAssembly math implementations.
    Some(if offset < 0 { exact.recip() } else { exact })
}

/// A normalized significand and its rounding residual times an exact power
/// of two. Carry the binary exponent separately so a negative octave can
/// take the reciprocal before its positive power overflows.
#[derive(Clone, Copy)]
struct ScaledPeriod {
    significand: f64,
    residual: f64,
    exponent: i64,
}

impl ScaledPeriod {
    fn new(ratio: f64) -> Self {
        let (scaled, shift) = if ratio < f64::MIN_POSITIVE {
            (ratio * normal_power_of_two(54), 54)
        } else {
            (ratio, 0)
        };
        let bits = scaled.to_bits();
        Self {
            significand: f64::from_bits((bits & ((1 << 52) - 1)) | 1f64.to_bits()),
            residual: 0.,
            exponent: ((bits >> 52) as i64) - 1023 - shift,
        }
    }

    fn normalize(significand: f64, residual: f64, exponent: i64) -> Self {
        let rounded = significand + residual;
        let residual = (significand - rounded) + residual;
        if rounded >= 2. {
            Self {
                significand: rounded * 0.5,
                residual: residual * 0.5,
                exponent: exponent + 1,
            }
        } else if rounded < 1. {
            Self {
                significand: rounded * 2.,
                residual: residual * 2.,
                exponent: exponent - 1,
            }
        } else {
            Self {
                significand: rounded,
                residual,
                exponent,
            }
        }
    }

    fn multiply(self, other: Self) -> Self {
        let product = self.significand * other.significand;
        let residual = self.significand.mul_add(other.significand, -product)
            + self.significand * other.residual
            + self.residual * other.significand;
        Self::normalize(product, residual, self.exponent + other.exponent)
    }

    fn reciprocal(self) -> Self {
        let inverse = self.significand.recip();
        let residual =
            ((-inverse).mul_add(self.significand, 1.) - inverse * self.residual) / self.significand;
        Self::normalize(inverse, residual, -self.exponent)
    }

    fn round(self) -> f64 {
        match self.exponent {
            1024.. => f64::INFINITY,
            -1022..=1023 => self.significand * normal_power_of_two(self.exponent),
            ..=-1076 => 0.,
            _ => {
                // Round the compensated pair in units of the least positive
                // f64. The low part resolves halfway cases without a second
                // rounding of the already rounded significand.
                let units = normal_power_of_two(self.exponent + 1074);
                let scaled = self.significand * units;
                let integral = scaled.floor() as u64;
                let midpoint_offset = 0.5 - (scaled - integral as f64);
                let correction = self.residual * units;
                let round_up = correction > midpoint_offset
                    || (correction == midpoint_offset && !integral.is_multiple_of(2));
                f64::from_bits(integral + u64::from(round_up))
            }
        }
    }
}

fn normal_power_of_two(exponent: i64) -> f64 {
    f64::from_bits(((exponent + 1023) as u64) << 52)
}
