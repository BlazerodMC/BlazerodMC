//! `SimplexNoise`: End islands and biome temperatures. Unlike Perlin noise, it computes
//! in `f64` and does not wrap its coordinates.

use super::{GRADIENTS, Lattice, Noise};
use crate::random::RandomSource;

#[derive(Clone, Debug)]
pub struct SimplexNoise {
    lattice: Lattice,
}

fn floor(v: f64) -> i32 {
    v.floor() as i32
}

impl SimplexNoise {
    pub fn new(random: &mut impl RandomSource) -> Self {
        Self {
            lattice: Lattice::new(random, 256.0),
        }
    }

    /// Without offset (`discardNoiseOffset`), but with the same draws.
    pub fn without_offset(random: &mut impl RandomSource) -> Self {
        Self {
            lattice: Lattice::new(random, 0.0),
        }
    }

    /// The gradient of a vertex, chosen among the first twelve.
    fn gradient(&self, i: i32, j: i32, k: Option<i32>) -> usize {
        let inner = k.map_or(0, |k| self.lattice.permute(k));
        let middle = self.lattice.permute(j.wrapping_add(inner));
        (self.lattice.permute(i.wrapping_add(middle)) % 12) as usize
    }

    pub fn sample_2d(&self, x: f64, y: f64) -> f32 {
        let sqrt_3 = 3.0_f64.sqrt();
        let skew = 0.5 * (sqrt_3 - 1.0);
        let unskew = (3.0 - sqrt_3) / 6.0;
        let x = x + self.lattice.offset[0];
        let y = y + self.lattice.offset[1];
        let s = (x + y) * skew;
        let i = floor(x + s);
        let j = floor(y + s);
        let t = f64::from(i.wrapping_add(j)) * unskew;
        let x0 = x - (f64::from(i) - t);
        let y0 = y - (f64::from(j) - t);
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let (ii, jj) = (i & 0xff, j & 0xff);
        let contribution = |di: i32, dj: i32, x: f64, y: f64| {
            let gradient = self.gradient(ii + di, jj + dj, None);
            corner(gradient, [x, y, 0.0], 0.5)
        };
        let sum = contribution(0, 0, x0, y0)
            + contribution(
                i1,
                j1,
                x0 - f64::from(i1) + unskew,
                y0 - f64::from(j1) + unskew,
            )
            + contribution(1, 1, x0 - 1.0 + 2.0 * unskew, y0 - 1.0 + 2.0 * unskew);
        (70.0 * sum) as f32
    }
}

/// The share of a vertex: zero beyond its radius, then to the fourth power.
fn corner(gradient: usize, [x, y, z]: [f64; 3], radius: f64) -> f64 {
    let t = radius - x * x - y * y - z * z;
    if t < 0.0 {
        return 0.0;
    }
    let [gx, gy, gz] = GRADIENTS[gradient].map(f64::from);
    let t = t * t;
    t * t * (gx * x + gy * y + gz * z)
}

impl Noise for SimplexNoise {
    fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        const SKEW: f64 = 1.0 / 3.0;
        const UNSKEW: f64 = 1.0 / 6.0;
        let position = [x, y, z];
        let p: [f64; 3] = std::array::from_fn(|a| position[a] + self.lattice.offset[a]);
        let s = (p[0] + p[1] + p[2]) * SKEW;
        let cell = p.map(|v| floor(v + s));
        let t = f64::from(cell[0].wrapping_add(cell[1]).wrapping_add(cell[2])) * UNSKEW;
        let d: [f64; 3] = std::array::from_fn(|a| p[a] - (f64::from(cell[a]) - t));
        // The two middle vertices of the tetrahedron, according to the order of the components.
        let (near, far) = match (d[0] >= d[1], d[1] >= d[2], d[0] >= d[2]) {
            (true, true, _) => ([1, 0, 0], [1, 1, 0]),
            (true, false, true) => ([1, 0, 0], [1, 0, 1]),
            (true, false, false) => ([0, 0, 1], [1, 0, 1]),
            (false, false, _) => ([0, 0, 1], [0, 1, 1]),
            (false, true, false) => ([0, 1, 0], [0, 1, 1]),
            (false, true, true) => ([0, 1, 0], [1, 1, 0]),
        };
        let base = cell.map(|v| v & 0xff);
        let contribution = |step: [i32; 3], shift: f64| {
            let at: [i32; 3] = std::array::from_fn(|a| base[a] + step[a]);
            let gradient = self.gradient(at[0], at[1], Some(at[2]));
            let relative = std::array::from_fn(|a| d[a] - f64::from(step[a]) + shift);
            corner(gradient, relative, 0.6)
        };
        let sum = contribution([0; 3], 0.0)
            + contribution(near, UNSKEW)
            + contribution(far, SKEW)
            + contribution([1; 3], 0.5);
        (32.0 * sum) as f32
    }
}
