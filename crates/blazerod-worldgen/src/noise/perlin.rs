//! `PerlinNoise` and `SmearedPerlinNoise`.

use super::{GRADIENTS, Lattice, Noise};
use crate::random::RandomSource;

/// Beyond this, coordinates wrap every 2²⁵ blocks, to keep their precision.
const WRAP: f64 = (1 << 25) as f64;
/// The largest `f64` below 2²⁴.
const WRAP_LIMIT: f64 = ((1 << 24) as f64).next_down();

fn wrap(x: f64) -> f64 {
    if (-WRAP_LIMIT..WRAP_LIMIT).contains(&x) {
        x
    } else {
        x - (x / WRAP + 0.5).floor() * WRAP
    }
}

fn smoothstep(x: f32) -> f32 {
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

fn lerp(alpha: f32, from: f32, to: f32) -> f32 {
    from + alpha * (to - from)
}

/// The height of one block of a column, seen by one noise: its cell, its place within
/// the cell and the weight of the upper corners.
pub struct Row {
    cell: i32,
    local: f32,
    weight: f32,
}

/// A noise whose values over a box share the work of its columns (`addToVolume`).
pub trait ColumnNoise: Noise {
    fn lattice(&self) -> &PerlinNoise;

    fn row(&self, y: f64) -> Row;
}

/// A wrapped and offset point: its cell and its place within the cell.
struct Point {
    cell: [i32; 3],
    fraction: [f64; 3],
}

/// Improved Perlin noise.
#[derive(Clone, Debug)]
pub struct PerlinNoise {
    lattice: Lattice,
}

impl PerlinNoise {
    pub fn new(random: &mut impl RandomSource) -> Self {
        Self {
            lattice: Lattice::new(random, 256.0),
        }
    }

    /// The cell of a coordinate along `axis`, and its place within the cell.
    fn split(&self, axis: usize, coordinate: f64) -> (i32, f64) {
        let shifted = wrap(coordinate) + self.lattice.offset[axis];
        // The conversion saturates, like Java's `(int)`.
        let cell = shifted.floor() as i32;
        (cell, shifted - f64::from(cell))
    }

    fn locate(&self, position: [f64; 3]) -> Point {
        let split: [(i32, f64); 3] = std::array::from_fn(|i| self.split(i, position[i]));
        Point {
            cell: split.map(|s| s.0),
            fraction: split.map(|s| s.1),
        }
    }

    /// Adds `amplitude × noise` to the values of a box, ordered `y`, `z`, then `x`. The
    /// gradients of a cell are drawn once for the blocks of a column which fall in it.
    /// A block that `wanted` refuses, given its index, is left alone.
    pub(super) fn add_columns(
        &self,
        [xs, zs]: [&[f64]; 2],
        rows: &[Row],
        xz_scale: f64,
        amplitude: f32,
        values: &mut [f32],
        wanted: &impl Fn(usize) -> bool,
    ) {
        if rows.is_empty() {
            return;
        }
        let permute = |i: i32| self.lattice.permute(i);
        let mut columns = values.chunks_exact_mut(rows.len()).enumerate();
        for &x in xs {
            let (x, fx) = self.split(0, x * xz_scale);
            let fx = fx as f32;
            let across = smoothstep(fx);
            let sides = [permute(x), permute(x.wrapping_add(1))];
            for (&z, (number, column)) in zs.iter().zip(&mut columns) {
                let first = number * rows.len();
                let (z, fz) = self.split(2, z * xz_scale);
                let fz = fz as f32;
                let deep = smoothstep(fz);
                // For the corner `dx + 2 dy + 4 dz`: what `x` and `z` give its dot
                // product, and its gradient along `y`.
                let corners = |y: i32| -> [(f32, f32); 8] {
                    std::array::from_fn(|i| {
                        let [dx, dy, dz] = [i & 1, i >> 1 & 1, i >> 2].map(|d| d as i32);
                        let row = permute(sides[dx as usize].wrapping_add(y).wrapping_add(dy));
                        let hash = permute(row.wrapping_add(z).wrapping_add(dz));
                        let [gx, gy, gz] = GRADIENTS[(hash & 15) as usize].map(f32::from);
                        (gx * (fx - dx as f32) + gz * (fz - dz as f32), gy)
                    })
                };
                let mut known = None;
                let mut drawn = [(0.0, 0.0); 8];
                for (i, (value, row)) in column.iter_mut().zip(rows).enumerate() {
                    if !wanted(first + i) {
                        continue;
                    }
                    if known != Some(row.cell) {
                        drawn = corners(row.cell);
                        known = Some(row.cell);
                    }
                    let (low, high) = (row.local, row.local - 1.0);
                    let dot = |i: usize, y: f32| drawn[i].0 + drawn[i].1 * y;
                    let face = |i| {
                        lerp(
                            row.weight,
                            lerp(across, dot(i, low), dot(i + 1, low)),
                            lerp(across, dot(i + 2, high), dot(i + 3, high)),
                        )
                    };
                    *value += amplitude * lerp(deep, face(0), face(4));
                }
            }
        }
    }

    /// Interpolates the dot products of the eight corners. `smooth_y` differs from
    /// `local[1]` for the smeared noise.
    fn blend(&self, cell: [i32; 3], local: [f32; 3], smooth_y: f32) -> f32 {
        let permute = |i: i32| self.lattice.permute(i);
        let [x, y, z] = cell;
        let corner = |dx: i32, dy: i32, dz: i32| {
            let column = permute(x.wrapping_add(dx));
            let row = permute(column.wrapping_add(y).wrapping_add(dy));
            let hash = permute(row.wrapping_add(z).wrapping_add(dz));
            let [gx, gy, gz] = GRADIENTS[(hash & 15) as usize].map(f32::from);
            gx * (local[0] - dx as f32) + gy * (local[1] - dy as f32) + gz * (local[2] - dz as f32)
        };
        let [ax, ay, az] = [local[0], smooth_y, local[2]].map(smoothstep);
        let face = |dz| {
            lerp(
                ay,
                lerp(ax, corner(0, 0, dz), corner(1, 0, dz)),
                lerp(ax, corner(0, 1, dz), corner(1, 1, dz)),
            )
        };
        lerp(az, face(0), face(1))
    }
}

impl Noise for PerlinNoise {
    fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        let point = self.locate([x, y, z]);
        let local = point.fraction.map(|v| v as f32);
        self.blend(point.cell, local, local[1])
    }
}

impl ColumnNoise for PerlinNoise {
    fn lattice(&self) -> &PerlinNoise {
        self
    }

    fn row(&self, y: f64) -> Row {
        let (cell, fraction) = self.split(1, y);
        let local = fraction as f32;
        Row {
            cell,
            local,
            weight: smoothstep(local),
        }
    }
}

/// Perlin noise whose height is taken in steps within each cell: the base terrain
/// (`BlendedNoise`).
#[derive(Clone, Debug)]
pub struct SmearedPerlinNoise {
    perlin: PerlinNoise,
    step: f64,
}

impl SmearedPerlinNoise {
    /// `step` is the height of one step.
    pub fn new(random: &mut impl RandomSource, step: f64) -> Self {
        Self {
            perlin: PerlinNoise::new(random),
            step,
        }
    }
}

impl SmearedPerlinNoise {
    /// The height within the cell, brought down by whole steps: `height` is that of the
    /// coordinate `y`.
    fn smear(&self, y: f64, height: f64) -> f32 {
        let limit = if y >= 0.0 && y < height { y } else { height };
        let shift = f64::from((limit / self.step + f64::from(1.0e-7_f32)).floor() as i32);
        (height - shift * self.step) as f32
    }
}

impl Noise for SmearedPerlinNoise {
    fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        let point = self.perlin.locate([x, y, z]);
        let height = point.fraction[1];
        let [fx, _, fz] = point.fraction.map(|v| v as f32);
        let local = [fx, self.smear(y, height), fz];
        self.perlin.blend(point.cell, local, height as f32)
    }
}

impl ColumnNoise for SmearedPerlinNoise {
    fn lattice(&self) -> &PerlinNoise {
        &self.perlin
    }

    fn row(&self, y: f64) -> Row {
        let (cell, height) = self.perlin.split(1, y);
        Row {
            cell,
            local: self.smear(y, height),
            weight: smoothstep(height as f32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `GradientNoise.wrap` limit: the largest `f64` below 2²⁴ is wrapped, its
    /// predecessor and the negated limit are not.
    #[test]
    fn coordinates_wrap_from_the_limit_on() {
        let limit = 16_777_216.0_f64.next_down();
        for kept in [-limit, limit.next_down()] {
            assert_eq!(wrap(kept), kept);
        }
        assert_eq!(wrap(limit), -16_777_216.0);
    }
}
