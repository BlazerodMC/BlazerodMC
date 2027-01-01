//! The nodes and their computation. The shape of each node is the one vanilla compiles: a
//! constant operand, disjoint bounds or a `clamp` with no effect change the operations,
//! hence sometimes the result.

use std::cell::RefCell;

use super::{
    interval::{Interval, java_max, java_min},
    spline::Spline,
};
use crate::noise::{BlendedNoise, Noise, NoiseStack, PerlinNoise, SimplexNoise};

pub(super) const X: u8 = 1;
pub(super) const Y: u8 = 2;
pub(super) const Z: u8 = 4;
pub(super) const ALL: u8 = X | Y | Z;

#[derive(Clone, Copy, Debug)]
pub(super) enum Unary {
    Abs,
    Square,
    Cube,
    HalfNegative,
    QuarterNegative,
    Negate,
    Reciprocal,
    Squeeze,
    Sign,
}

/// `Math.signum`: keeps signed zeros and `NaN`.
pub(super) fn signum(v: f32) -> f32 {
    if v == 0.0 || v.is_nan() {
        v
    } else {
        v.signum()
    }
}

impl Unary {
    #[inline]
    pub fn apply(self, v: f32) -> f32 {
        match self {
            Self::Abs => v.abs(),
            Self::Square => v * v,
            Self::Cube => v * v * v,
            Self::HalfNegative if v > 0.0 => v,
            Self::HalfNegative => v * 0.5,
            Self::QuarterNegative if v > 0.0 => v,
            Self::QuarterNegative => v * 0.25,
            Self::Negate => -v,
            Self::Reciprocal => 1.0 / v,
            Self::Squeeze => {
                let c = java_min(1.0, java_max(v, -1.0));
                c / 2.0 - c * c * c / 24.0
            }
            Self::Sign => signum(v),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

impl Binary {
    /// The operation over a volume, which always reads both operands.
    #[inline]
    pub fn over_volume(self, a: f32, b: f32) -> f32 {
        match self {
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a * b,
            Self::Div => a / b,
            Self::Min if b < a => b,
            Self::Max if b > a => b,
            Self::Min | Self::Max => a,
        }
    }

    /// The operation of a `WithConstant` node on the value `v` of its variable operand.
    #[inline]
    pub fn with_constant(self, v: f32, constant: f32, volume: bool) -> f32 {
        match self {
            Self::Sub | Self::Div => self.over_volume(constant, v),
            Self::Min if !volume => java_min(v, constant),
            Self::Max if !volume => java_max(v, constant),
            _ => self.over_volume(v, constant),
        }
    }
}

/// From `from` to `to`; an end is read only if the result depends on it.
#[inline]
pub(super) fn lerp(alpha: f32, from: impl Fn() -> f32, to: impl Fn() -> f32) -> f32 {
    if alpha == 0.0 {
        from()
    } else if alpha == 1.0 {
        to()
    } else {
        let from = from();
        from + alpha * (to() - from)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Rounding {
    Floor,
    Round,
    Ceil,
    Truncate,
}

impl Rounding {
    pub fn apply(self, v: f32) -> f32 {
        match self {
            Self::Floor => v.floor(),
            // `Math.round`: to nearest, halves upwards, then bounded to an int.
            Self::Round => (f64::from(v) + 0.5).floor() as i32 as f32,
            Self::Ceil => v.ceil(),
            Self::Truncate if v > 0.0 => v.floor(),
            Self::Truncate => v.ceil(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Tiling {
    Clamp,
    Repeat,
    Mirror,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Metric {
    Euclidean,
    EuclideanSquared,
    Manhattan,
    Chebyshev,
}

#[derive(Clone, Debug)]
pub(super) enum Node {
    Constant(f32),
    /// `blend_alpha` or `blend_offset` with nothing to blend: the value is fixed, but
    /// vanilla does not compile it as a constant.
    Neutral(f32, u8),
    /// `beardifier`: what the structures of a chunk add while it is filled, zero
    /// elsewhere.
    Beardifier,
    /// `blend_density`, or an operation that its bounds make ineffective.
    Same(usize),
    /// `cache`: over a volume, computed once for each box it is asked for.
    Cache(usize),
    Unary(Unary, usize),
    /// `bound`: the bound of the right operand that spares computing it (`min`, `max`).
    Binary {
        op: Binary,
        left: usize,
        right: usize,
        bound: f32,
    },
    /// One of the two operands is constant: `value` is on the right, except for `Sub` and
    /// `Div`, where only a constant on the left keeps this form.
    WithConstant {
        op: Binary,
        input: usize,
        value: f32,
    },
    Clamp {
        input: usize,
        min: f32,
        max: f32,
    },
    Round {
        rounding: Rounding,
        input: usize,
        multiple: Option<usize>,
    },
    Noise {
        noise: usize,
        xz_scale: f64,
        y_scale: f64,
    },
    ShiftedNoise {
        noise: usize,
        xz_scale: f64,
        y_scale: f64,
        shift: [usize; 3],
    },
    /// `shift_b`: the noise at (z, x, 0).
    ShiftB(usize),
    Blended(usize),
    EndIslands(usize),
    Gradient {
        axis: usize,
        tiling: Tiling,
        from: i32,
        to: i32,
        from_value: f32,
        factor: f32,
    },
    Distance {
        point: [i32; 3],
        metric: Metric,
    },
    Spline(Spline),
    Lerp {
        alpha: usize,
        first: usize,
        second: usize,
    },
    RangeChoice {
        input: usize,
        min: f32,
        max: f32,
        inside: usize,
        outside: usize,
    },
    IntervalSelect {
        input: usize,
        thresholds: Vec<f32>,
        functions: Vec<usize>,
    },
    Slice {
        axis: usize,
        coordinate: i32,
        input: usize,
    },
    FindTopSurface {
        density: usize,
        upper_bound: usize,
        lower_bound: i32,
        cell_height: i32,
        /// What loading counted: the search stops there whatever the bounds are worth.
        max_probes: u64,
    },
    Upscale {
        input: usize,
        cell: [i32; 3],
        linear: bool,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub node: Node,
    pub range: Interval,
    /// The axes the value depends on (`domainAxes`).
    pub axes: u8,
    pub depth: u16,
    pub work: u64,
    /// An `upscale` would be reached by the volume computation of this node.
    pub upscales: bool,
}

impl Entry {
    /// The axes at 0 when read by a node of axes `parent`: those the reader has and this
    /// node has not (`SliceUniformAxes`), which shows through an `upscale`. One that the
    /// reader has not either keeps its coordinate, as a `slice` above may have set it.
    pub fn slices(&self, parent: u8) -> u8 {
        parent & !self.axes
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Graph {
    pub entries: Vec<Entry>,
    pub noises: Vec<NoiseStack<PerlinNoise>>,
    pub blended: Vec<BlendedNoise>,
    pub islands: Vec<SimplexNoise>,
}

/// The last value of each cache met at a point, as vanilla keeps it
/// (`SamplerContext.sampleValueCached`): by input, block and computation.
pub(super) type Memo = RefCell<Vec<(usize, [i32; 3], bool, f32)>>;

/// The height of the outer End islands around a section of 8 blocks
/// (`EndIslandFunction`).
fn island_height(noise: &SimplexNoise, x: i32, z: i32) -> f32 {
    let (chunk_x, chunk_z) = (x / 2, z / 2);
    let (sub_x, sub_z) = (x % 2, z % 2);
    let mut height = -100.0_f32;
    for dx in -12..=12 {
        for dz in -12..=12 {
            let total_x = i64::from(chunk_x + dx);
            let total_z = i64::from(chunk_z + dz);
            if total_x * total_x + total_z * total_z > 4096
                && noise.sample_2d(total_x as f64, total_z as f64) < -0.9
            {
                let size =
                    ((total_x as f32).abs() * 3439.0 + (total_z as f32).abs() * 147.0) % 13.0 + 9.0;
                let away_x = (sub_x - dx * 2) as f32;
                let away_z = (sub_z - dz * 2) as f32;
                let island = 100.0 - (away_x * away_x + away_z * away_z).sqrt() * size;
                height = height.max(island.clamp(-100.0, 80.0));
            }
        }
    }
    height
}

impl Graph {
    pub fn point(&self, node: usize, block: [i32; 3]) -> f32 {
        self.value(node, block, false, ALL, &Memo::default())
    }

    /// The value of a node; `volume` chooses which vanilla computation to reproduce.
    /// `parent` holds the axes of the node which reads it.
    fn value(&self, node: usize, block: [i32; 3], volume: bool, parent: u8, memo: &Memo) -> f32 {
        let entry = &self.entries[node];
        let mut block = block;
        for (axis, coordinate) in block.iter_mut().enumerate() {
            if entry.slices(parent) & (1 << axis) != 0 {
                *coordinate = 0;
            }
        }
        match entry.node {
            Node::Slice {
                axis,
                coordinate,
                input,
            } => {
                let mut sliced = block;
                sliced[axis] = coordinate;
                self.value(input, sliced, volume, entry.axes, memo)
            }
            // Vanilla compiles the input of a cache on its own, as it does a root.
            Node::Cache(input) => self.cached(input, block, volume, memo),
            Node::Upscale {
                input,
                cell,
                linear,
            } => self.upscale(input, block, cell, linear, entry.axes, memo),
            _ => {
                // The search itself is sliced at 0, wherever it is read from.
                if matches!(entry.node, Node::FindTopSurface { .. }) {
                    block[1] = 0;
                }
                let at = |node: usize| self.value(node, block, volume, entry.axes, memo);
                self.compute(entry, block, volume, &at)
            }
        }
    }

    fn cached(&self, input: usize, block: [i32; 3], volume: bool, memo: &Memo) -> f32 {
        let same = |kept: &(usize, [i32; 3], bool, f32)| kept.0 == input && kept.2 == volume;
        if let Some(kept) = memo.borrow().iter().find(|k| same(k))
            && kept.1 == block
        {
            return kept.3;
        }
        let value = self.value(input, block, volume, ALL, memo);
        let mut memo = memo.borrow_mut();
        match memo.iter_mut().find(|k| same(k)) {
            Some(kept) => (kept.1, kept.3) = (block, value),
            None => memo.push((input, block, volume, value)),
        }
        value
    }

    /// The operation of a node which reads its children at its own block, their values
    /// given by `at`. Point and volume evaluations share it.
    pub fn compute(
        &self,
        entry: &Entry,
        block: [i32; 3],
        volume: bool,
        at: &impl Fn(usize) -> f32,
    ) -> f32 {
        let [x, y, z] = block;
        match &entry.node {
            Node::Constant(value) | Node::Neutral(value, _) => *value,
            Node::Beardifier => 0.0,
            Node::Same(input) | Node::Cache(input) => at(*input),
            Node::Unary(op, input) => op.apply(at(*input)),
            Node::Binary {
                op,
                left,
                right,
                bound,
            } => {
                let a = at(*left);
                // At a point, vanilla skips the right operand when the left one is enough; over a
                // volume, it computes it and compares.
                match op {
                    _ if volume => op.over_volume(a, at(*right)),
                    Binary::Add => a + at(*right),
                    Binary::Sub => a - at(*right),
                    Binary::Mul | Binary::Div if a == 0.0 => 0.0,
                    Binary::Mul => a * at(*right),
                    Binary::Div => a / at(*right),
                    Binary::Min if a <= *bound => a,
                    Binary::Min => java_min(a, at(*right)),
                    Binary::Max if a >= *bound => a,
                    Binary::Max => java_max(a, at(*right)),
                }
            }
            Node::WithConstant { op, input, value } => op.with_constant(at(*input), *value, volume),
            Node::Clamp { input, min, max } => java_min(*max, java_max(at(*input), *min)),
            Node::Round {
                rounding,
                input,
                multiple,
            } => {
                let v = at(*input);
                match multiple.map(at) {
                    None => rounding.apply(v),
                    Some(0.0) => v,
                    Some(multiple) => rounding.apply(v / multiple) * multiple,
                }
            }
            Node::Noise {
                noise,
                xz_scale,
                y_scale,
            } => {
                let noise = &self.noises[*noise];
                if volume {
                    noise.sample_scaled(block, *xz_scale, *y_scale)
                } else {
                    noise.sample(
                        f64::from(x) * xz_scale,
                        f64::from(y) * y_scale,
                        f64::from(z) * xz_scale,
                    )
                }
            }
            Node::ShiftedNoise {
                noise,
                xz_scale,
                y_scale,
                shift,
            } => self.noises[*noise].sample(
                f64::from(x) * xz_scale + f64::from(at(shift[0])),
                f64::from(y) * y_scale + f64::from(at(shift[1])),
                f64::from(z) * xz_scale + f64::from(at(shift[2])),
            ),
            Node::ShiftB(noise) => {
                self.noises[*noise].sample(f64::from(z) * 0.25, f64::from(x) * 0.25, 0.0) * 4.0
            }
            // The frequencies of a blended noise are powers of two: at a point as over a
            // volume, the products are exact.
            Node::Blended(noise) => self.blended[*noise].sample_block(x, y, z),
            Node::EndIslands(noise) => {
                (island_height(&self.islands[*noise], x / 8, z / 8) - 8.0) / 128.0
            }
            Node::Gradient {
                axis,
                tiling,
                from,
                to,
                from_value,
                factor,
            } => {
                let coordinate = block[*axis];
                let range = to.wrapping_sub(*from);
                let relative = coordinate.wrapping_sub(*from);
                // Java's `floorDiv` and `floorMod`, the span possibly being negative.
                let tile = relative.wrapping_div(range)
                    - i32::from(relative.wrapping_rem(range) != 0 && (relative < 0) != (range < 0));
                let local = relative.wrapping_sub(tile.wrapping_mul(range));
                let steps = match tiling {
                    Tiling::Clamp => coordinate
                        .clamp(*from.min(to), *from.max(to))
                        .wrapping_sub(*from),
                    Tiling::Repeat => local,
                    Tiling::Mirror if tile & 1 == 0 => local,
                    Tiling::Mirror => range.wrapping_sub(local),
                };
                from_value + steps as f32 * factor
            }
            Node::Distance { point, metric } => {
                let [a, b, c] = [0, 1, 2].map(|i| point[i].wrapping_sub(block[i]) as f32);
                match metric {
                    Metric::Euclidean => (a * a + b * b + c * c).sqrt(),
                    Metric::EuclideanSquared => a * a + b * b + c * c,
                    Metric::Manhattan => a.abs() + b.abs() + c.abs(),
                    Metric::Chebyshev => a.abs().max(b.abs()).max(c.abs()),
                }
            }
            Node::Spline(spline) => spline.sample(at),
            Node::Lerp {
                alpha,
                first,
                second,
            } => lerp(at(*alpha), || at(*first), || at(*second)),
            Node::RangeChoice {
                input,
                min,
                max,
                inside,
                outside,
            } => {
                let v = at(*input);
                at(if v >= *min && v < *max {
                    *inside
                } else {
                    *outside
                })
            }
            Node::IntervalSelect {
                input,
                thresholds,
                functions,
            } => {
                let v = at(*input);
                let index = thresholds.iter().position(|&threshold| v < threshold);
                at(functions[index.unwrap_or(thresholds.len())])
            }
            Node::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
                max_probes,
            } => {
                let cells = (at(*upper_bound) / *cell_height as f32).floor() as i32;
                let mut probe = cells.wrapping_mul(*cell_height);
                let memo = Memo::default();
                for _ in 0..*max_probes {
                    if probe <= *lower_bound {
                        break;
                    }
                    if self.value(*density, [x, probe, z], false, entry.axes, &memo) > 0.0 {
                        return probe as f32;
                    }
                    probe = probe.saturating_sub(*cell_height);
                }
                *lower_bound as f32
            }
            Node::Slice { .. } | Node::Upscale { .. } => {
                unreachable!("they read their input elsewhere: see `value`")
            }
        }
    }

    /// The value at a point of an `upscale` (`UpscaleFunction.Sampler.sampleValue`).
    /// None exists under a volume computation: loading refuses it.
    fn upscale(
        &self,
        input: usize,
        block: [i32; 3],
        cell: [i32; 3],
        linear: bool,
        axes: u8,
        memo: &Memo,
    ) -> f32 {
        let within: [i32; 3] = std::array::from_fn(|i| block[i].rem_euclid(cell[i]));
        let origin: [i32; 3] = std::array::from_fn(|i| block[i].wrapping_sub(within[i]));
        if !linear {
            return self.value(input, origin, false, axes, memo);
        }
        if within == [0; 3] {
            return self.value(input, block, false, axes, memo);
        }
        // The eight corners of the cell, computed as a volume, then reduced along x, z
        // and y by weighted sums.
        let corner = |dx: i32, dy: i32, dz: i32| {
            let at = [dx, dy, dz];
            let position =
                std::array::from_fn(|i| origin[i].wrapping_add(at[i].wrapping_mul(cell[i])));
            self.value(input, position, true, axes, memo)
        };
        let weights: [(f32, f32); 3] = std::array::from_fn(|i| {
            let alpha = within[i] as f32 / cell[i] as f32;
            (1.0 - alpha, alpha)
        });
        let mix = |axis: usize, a: f32, b: f32| weights[axis].0 * a + weights[axis].1 * b;
        let edge = |dy, dz| mix(0, corner(0, dy, dz), corner(1, dy, dz));
        let face = |dy| mix(2, edge(dy, 0), edge(dy, 1));
        mix(1, face(0), face(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bounds that say less than the values must cost a wrong surface, never an endless search.
    #[test]
    fn a_surface_search_stops_at_the_count_made_at_load() {
        let entry = |node| Entry {
            node,
            range: Interval::exact(0.0),
            axes: X | Y | Z,
            depth: 1,
            work: 1,
            upscales: false,
        };
        // Solid at 990 and below: the fifth probe from 1030, by steps of 10.
        let search = |max_probes| {
            let density = Node::Gradient {
                axis: 1,
                tiling: Tiling::Clamp,
                from: 990,
                to: 991,
                from_value: 1.0,
                factor: -1.0,
            };
            let surface = Node::FindTopSurface {
                density: 0,
                upper_bound: 1,
                lower_bound: 0,
                cell_height: 10,
                max_probes,
            };
            let entries = [density, Node::Constant(1030.0), surface];
            let graph = Graph {
                entries: entries.map(entry).into(),
                ..Graph::default()
            };
            graph.point(2, [0; 3])
        };
        assert_eq!(search(5), 990.0);
        assert_eq!(search(4), 0.0);
    }
}
