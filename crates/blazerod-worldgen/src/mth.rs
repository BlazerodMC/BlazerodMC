//! `Mth.sin` and `Mth.cos`: vanilla's table, whose rounding shows.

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
