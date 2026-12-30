//! `Beardifier`: the ground raised under the pieces of a structure and cleared over them,
//! as density added to that of the noise while a chunk is filled.

use std::sync::LazyLock;

use super::{BoundingBox, PieceKind, Start, TerrainAdjustment, pool::Projection};

/// How far around its own a chunk looks for pieces and junctions.
const CLOSE: i32 = 12;
/// No piece or junction changes a block further from all of them.
const AFFECTED: i32 = 24;
/// The side of [`KERNEL`], whose middle is at `CLOSE`.
const SIDE: i32 = 2 * CLOSE;

/// `BEARD_KERNEL`: `z`, then `x`, then `y`.
static KERNEL: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let around = || (-CLOSE..CLOSE).map(f64::from);
    let value = |x: f64, y: f64, z: f64| {
        let square = x * x + (y + 0.5) * (y + 0.5) + z * z;
        std::f64::consts::E.powf(-square / 16.0) as f32
    };
    around()
        .flat_map(|z| around().flat_map(move |x| around().map(move |y| value(x, y, z))))
        .collect()
});

#[derive(Debug)]
struct Rigid {
    bounds: BoundingBox,
    adaptation: TerrainAdjustment,
    /// From the bottom of its box to the ground.
    ground_delta: i32,
}

/// What shapes the ground of one chunk.
#[derive(Debug)]
pub struct Ground {
    rigid: Vec<Rigid>,
    junctions: Vec<[i32; 3]>,
    /// No block out of it is changed.
    affected: BoundingBox,
}

impl Ground {
    /// `forStructuresInChunk`, from the starts which reach `chunk` and what each one's
    /// structure does to the ground; none where nothing shapes it.
    #[must_use]
    pub fn new<'a>(
        starts: impl IntoIterator<Item = (&'a Start, TerrainAdjustment)>,
        chunk: [i32; 2],
    ) -> Option<Self> {
        let [x, z] = chunk.map(|c| c.saturating_mul(16));
        let [low_x, low_z] = [x, z].map(|at| at.saturating_sub(CLOSE));
        let [high_x, high_z] = [x, z].map(|at| at.saturating_add(15 + CLOSE));
        let mut ground = Self {
            rigid: Vec::new(),
            junctions: Vec::new(),
            affected: BoundingBox {
                min: [i32::MAX; 3],
                max: [i32::MIN; 3],
            },
        };
        for (start, adaptation) in starts {
            if adaptation == TerrainAdjustment::None {
                continue;
            }
            for piece in &start.pieces {
                let bounds = piece.bounds;
                if bounds.max[0] < low_x
                    || bounds.min[0] > high_x
                    || bounds.max[2] < low_z
                    || bounds.min[2] > high_z
                {
                    continue;
                }
                let (ground_delta, junctions) = match &piece.kind {
                    PieceKind::Jigsaw(part) => {
                        let rigid = part.projection == Projection::Rigid;
                        (rigid.then_some(part.ground_delta), &part.junctions[..])
                    }
                    _ => (Some(0), &[][..]),
                };
                if let Some(ground_delta) = ground_delta {
                    ground.include(bounds);
                    ground.rigid.push(Rigid {
                        bounds,
                        adaptation,
                        ground_delta,
                    });
                }
                for junction in junctions {
                    let at = junction.source;
                    if at[0] > low_x && at[2] > low_z && at[0] < high_x && at[2] < high_z {
                        ground.include(BoundingBox { min: at, max: at });
                        ground.junctions.push(at);
                    }
                }
            }
        }
        if ground.rigid.is_empty() && ground.junctions.is_empty() {
            return None;
        }
        let affected = &mut ground.affected;
        affected.min = affected.min.map(|at| at.saturating_sub(AFFECTED));
        affected.max = affected.max.map(|at| at.saturating_add(AFFECTED));
        Some(ground)
    }

    fn include(&mut self, bounds: BoundingBox) {
        let affected = &mut self.affected;
        affected.min = std::array::from_fn(|a| affected.min[a].min(bounds.min[a]));
        affected.max = std::array::from_fn(|a| affected.max[a].max(bounds.max[a]));
    }

    /// What is added to the density of the noise at `block`.
    #[must_use]
    pub fn density(&self, block: [i32; 3]) -> f32 {
        let affected = &self.affected;
        if (0..3).any(|a| block[a] < affected.min[a] || block[a] > affected.max[a]) {
            return 0.0;
        }
        let [x, y, z] = block;
        let mut density = 0.0;
        for piece in &self.rigid {
            let BoundingBox { min, max } = piece.bounds;
            // How far out of the box along an axis.
            let out = |at: i32, low: i32, high: i32| {
                low.saturating_sub(at).max(at.saturating_sub(high)).max(0)
            };
            let [dx, dz] = [out(x, min[0], max[0]), out(z, min[2], max[2])];
            let floor = min[1].saturating_add(piece.ground_delta);
            let above = y.saturating_sub(floor);
            density += match piece.adaptation {
                TerrainAdjustment::None => 0.0,
                TerrainAdjustment::Bury => bury([dx as f32, above as f32 / 2.0, dz as f32]),
                TerrainAdjustment::BeardThin => beard([dx, above, dz], above) * 0.8,
                TerrainAdjustment::BeardBox => beard([dx, out(y, floor, max[1]), dz], above) * 0.8,
                TerrainAdjustment::Encapsulate => {
                    let dy = out(y, min[1], max[1]);
                    bury([dx, dy, dz].map(|d| d as f32 / 2.0)) * 0.8
                }
            };
        }
        for junction in &self.junctions {
            let away: [i32; 3] = std::array::from_fn(|a| block[a].saturating_sub(junction[a]));
            density += beard(away, away[1]) * 0.4;
        }
        density
    }
}

/// `getBuryContribution`: solid within 6 blocks.
fn bury([x, y, z]: [f32; 3]) -> f32 {
    let square = x * x + y * y + z * z;
    if square >= 36.0 {
        0.0
    } else {
        1.0 - f64::from(square).sqrt() as f32 / 6.0
    }
}

/// `getBeardContribution`: at `away` from a piece, `above` its ground.
fn beard(away: [i32; 3], above: i32) -> f32 {
    let [Some(x), Some(y), Some(z)] = away.map(|d| {
        let index = d.saturating_add(CLOSE);
        (0..SIDE).contains(&index).then_some(index as usize)
    }) else {
        return 0.0;
    };
    let dy = above as f32 + 0.5;
    let [dx, dz] = [away[0] as f32, away[2] as f32];
    let square = dx * dx + dy * dy + dz * dz;
    let value = -dy * inverse_root(f64::from(square / 2.0)) as f32 / 2.0;
    let side = SIDE as usize;
    value * KERNEL[(z * side + x) * side + y]
}

/// `Mth.fastInvSqrt`, whose error is part of the terrain.
fn inverse_root(value: f64) -> f64 {
    let half = 0.5 * value;
    let guess = 6_910_469_410_427_058_090_i64 - (value.to_bits() as i64 >> 1);
    let guess = f64::from_bits(guess as u64);
    guess * (1.5 - half * guess * guess)
}

#[cfg(test)]
mod tests;
