//! `Mth.sin` and `Mth.cos`: vanilla's table, whose rounding shows.

use std::sync::LazyLock;

const SCALE: f64 = 10_430.378_350_470_453;

/// Entry `index` of the `Mth` table, recomputed. Only the half turn differs from the
/// computation: vanilla forces zero there.
fn table(index: i64) -> f32 {
    match index & 0xffff {
        32768 => 0.0,
        index => (index as f64 / SCALE).sin() as f32,
    }
}

/// `Mth.sin`.
pub fn sin(angle: f32) -> f32 {
    let angle = f64::from(angle);
    let value = table((angle.abs() * SCALE + 0.5) as i64);
    if angle >= 0.0 { value } else { -value }
}

/// `Mth.cos`.
pub fn cos(angle: f32) -> f32 {
    table((f64::from(angle).abs() * SCALE + 16384.0 + 0.5) as i64)
}

/// `Mth.atan2`: from a table of 257 angles and one step of correction, not the exact value.
/// The table is that of the platform's `asin` and `cos`, a few entries of which are one bit
/// from Java's: far below what the `float` angles made of it keep.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    /// Added to a number under 2, it leaves it in 256ths in the low bits.
    const BIAS: f64 = f64::from_bits(4_805_340_802_404_319_232);
    /// The arcsine of each 256th, and its cosine.
    static ANGLES: LazyLock<[(f64, f64); 257]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let angle = (i as f64 / 256.0).asin();
            (angle, angle.cos())
        })
    });
    let square = x * x + y * y;
    if square.is_nan() {
        return f64::NAN;
    }
    let (mut across, mut up) = (x.abs(), y.abs());
    let steep = up > across;
    if steep {
        std::mem::swap(&mut across, &mut up);
    }
    // `fastInvSqrt`.
    let guess = f64::from_bits(6_910_469_410_427_058_090_u64.wrapping_sub(square.to_bits() >> 1));
    let inverse = guess * (1.5 - 0.5 * square * guess * guess);
    across *= inverse;
    up *= inverse;
    let biased = BIAS + up;
    // Out of the table for numbers too large to be squared, where vanilla throws.
    let Some(&(angle, cos)) = ANGLES.get(biased.to_bits() as u32 as usize) else {
        return f64::NAN;
    };
    let sin = up * cos - across * (biased - BIAS);
    let mut theta = angle + (6.0 + sin * sin) * sin * 0.166_666_666_666_666_66;
    if steep {
        theta = std::f64::consts::FRAC_PI_2 - theta;
    }
    if x < 0.0 {
        theta = std::f64::consts::PI - theta;
    }
    if y < 0.0 { -theta } else { theta }
}

#[cfg(test)]
mod tests {
    /// Vectors from calling `Mth.atan2` of 26.4.1, to the last bits.
    #[test]
    fn atan2_is_that_of_vanilla() {
        for (y, x, bits) in [
            (0.0, 1.0, 0_i64),
            (1.0, 1.0, 4_605_249_457_056_305_454),
            (1.0, -2.0, 4_613_212_615_730_568_690),
            (-3.0, 0.5, -4_614_362_741_391_747_395),
            (-0.25, -7.0, -4_609_195_766_772_315_496),
            (12.62, 3.0, 4_608_701_985_994_070_263),
            (0.0, 0.0, 0),
            // Too large to be squared.
            (5.0, 1e200, -4_503_599_627_370_496),
        ] {
            let (found, wanted) = (super::atan2(y, x), f64::from_bits(bits as u64));
            let near = found == wanted || (found - wanted).abs() < 1e-15;
            assert!(near, "{y} {x}: {found} for {wanted}");
        }
    }
}
