//! Evaluation over a box of blocks, as terrain generation does it (`sampleVolume`): a
//! node computes all its values before its parent reads them.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use super::{
    eval::{ALL, Entry, Graph, Node, lerp},
    interval::{java_max, java_min},
};

/// A box of blocks. Its values are ordered as vanilla's buffers: `y` first, then `z`,
/// then `x`.
#[derive(Clone, Copy, Debug)]
pub struct Volume {
    pub min: [i32; 3],
    pub size: [u32; 3],
}

/// A volume whose blocks may be apart: the corners of the cells of an `upscale`.
#[derive(Clone, Copy, PartialEq)]
struct Grid {
    min: [i32; 3],
    size: [usize; 3],
    step: [i32; 3],
}

impl Grid {
    fn len(&self) -> usize {
        self.size.iter().product()
    }

    fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        y + (z + x * self.size[2]) * self.size[1]
    }

    /// The position of the value of index `i` along each axis.
    fn position(&self, i: usize) -> [usize; 3] {
        let [_, height, depth] = self.size;
        [i / height / depth, i % height, i / height % depth]
    }

    fn block(&self, i: usize) -> [i32; 3] {
        let position = self.position(i);
        std::array::from_fn(|a| {
            self.min[a].wrapping_add((position[a] as i32).wrapping_mul(self.step[a]))
        })
    }

    /// The block coordinates along each axis.
    fn coordinates(&self) -> [Vec<f64>; 3] {
        std::array::from_fn(|a| {
            (0..self.size[a] as i32)
                .map(|i| f64::from(self.min[a].wrapping_add(i.wrapping_mul(self.step[a]))))
                .collect()
        })
    }

    /// The same grid, `axis` reduced to the single coordinate `at`.
    fn slice(mut self, axis: usize, at: i32) -> Self {
        (self.min[axis], self.size[axis], self.step[axis]) = (at, 1, 1);
        self
    }

    /// The values over `self` of what was computed over `source`, the same grid with
    /// some axes sliced.
    fn repeat(&self, source: &Self, values: &[f32]) -> Values {
        Rc::new(
            (0..self.len())
                .map(|i| {
                    let mut position = self.position(i);
                    for (p, &size) in position.iter_mut().zip(&source.size) {
                        *p = (*p).min(size - 1);
                    }
                    values[source.index(position)]
                })
                .collect(),
        )
    }
}

/// How one axis of an `upscale` is computed over a volume (`UpscaleFunction.Axis`).
struct Plan {
    /// The corners along this axis.
    min: i32,
    step: i32,
    count: usize,
    /// The first block of the first cell, relative to the volume: zero or before it.
    offset: i32,
    cell: i32,
    linear: bool,
}

impl Plan {
    /// The corners for `size` blocks `step` apart from `min`, in cells of `cell` blocks,
    /// and where each block lies among them: `offset` and `cell` of the plan count in
    /// blocks of the volume. `None` where the blocks do not fall evenly in the cells,
    /// so that every one of them has to be computed.
    fn new(min: i32, size: usize, step: i32, cell: i32, linear: bool) -> Option<Self> {
        // A single block has no neighbour: it counts as a whole cell from the next.
        let apart = if size == 1 { cell } else { step };
        // Every block asked for is itself a corner.
        if apart % cell == 0 && min.rem_euclid(cell) == 0 {
            return Some(Self {
                min,
                step: apart,
                count: size,
                offset: 0,
                cell: 1,
                linear: false,
            });
        }
        if cell % apart != 0 {
            return None;
        }
        // From here on lengths count in units, the distance from a block to the next: how
        // far the first block is into its cell, and the units a cell holds.
        let unit = if size == 1 { 1 } else { apart };
        let into = min.rem_euclid(cell);
        if into % unit != 0 {
            return None;
        }
        let (lead, per) = (into / unit, cell / unit);
        let last = lead + size as i32 - 1;
        // Between two corners, the one after the last block is needed too.
        let after = i32::from(linear && last.rem_euclid(per) != 0);
        Some(Self {
            min: min.wrapping_sub(into),
            step: cell,
            count: (last.div_euclid(per) + 1 + after) as usize,
            offset: -lead,
            cell: per,
            linear,
        })
    }

    /// For the block of index `i`: the corner before it, the one after, and how far it
    /// is from the first.
    fn around(&self, i: usize) -> (usize, usize, i32) {
        let relative = i as i32 - self.offset;
        let corner = (relative / self.cell) as usize;
        let next = (corner + 1).min(self.count - 1);
        (corner, next, relative % self.cell)
    }
}

/// The values of one node over a grid.
type Values = Rc<Vec<f32>>;

/// One volume computation, with the values of the caches met so far.
struct Filler<'a> {
    graph: &'a Graph,
    /// One box for each cache, as vanilla (`SamplerContext.sampleVolumeCached`): the last
    /// one it was asked for.
    cached: RefCell<HashMap<usize, (Grid, Values)>>,
    /// What `beardifier` adds at a block; nothing without it.
    ground: Option<&'a dyn Fn([i32; 3]) -> f32>,
}

impl Graph {
    pub(super) fn fill(&self, node: usize, volume: Volume) -> Vec<f32> {
        self.fill_apart(node, volume, 1)
    }

    pub(super) fn fill_apart(&self, node: usize, volume: Volume, step: i32) -> Vec<f32> {
        self.fill_shaped(node, volume, step, None)
    }

    pub(super) fn fill_shaped(
        &self,
        node: usize,
        volume: Volume,
        step: i32,
        ground: Option<&dyn Fn([i32; 3]) -> f32>,
    ) -> Vec<f32> {
        let grid = Grid {
            min: volume.min,
            size: volume.size.map(|s| s as usize),
            step: [step; 3],
        };
        if grid.len() == 0 {
            return Vec::new();
        }
        let filler = Filler {
            graph: self,
            cached: RefCell::default(),
            ground,
        };
        Rc::unwrap_or_clone(filler.fill(node, grid, ALL))
    }
}

impl Filler<'_> {
    /// `parent` holds the axes of the node which reads this one.
    fn fill(&self, node: usize, grid: Grid, parent: u8) -> Values {
        let entry = &self.graph.entries[node];
        // An axis sliced at 0 is computed once, then repeated.
        let mut used = grid;
        for axis in 0..3 {
            if entry.slices(parent) & (1 << axis) != 0 {
                used = used.slice(axis, 0);
            }
        }
        let values = self.exact(entry, used);
        if used == grid {
            values
        } else {
            grid.repeat(&used, &values)
        }
    }

    fn exact(&self, entry: &Entry, grid: Grid) -> Values {
        match entry.node {
            Node::Slice {
                axis,
                coordinate,
                input,
            } => {
                let sliced = grid.slice(axis, coordinate);
                grid.repeat(&sliced, &self.fill(input, sliced, entry.axes))
            }
            Node::Cache(input) => {
                if let Some((kept, values)) = self.cached.borrow().get(&input)
                    && *kept == grid
                {
                    return values.clone();
                }
                let values = self.fill(input, grid, ALL);
                self.cached
                    .borrow_mut()
                    .insert(input, (grid, values.clone()));
                values
            }
            Node::Upscale {
                input,
                cell,
                linear,
            } => self.upscale(input, grid, cell, linear, entry.axes),
            // The search is sliced at 0 along `y`, wherever it is read from.
            Node::FindTopSurface { .. } => {
                let sliced = grid.slice(1, 0);
                grid.repeat(&sliced, &self.block_by_block(entry, sliced))
            }
            _ => self.elementwise(entry, grid),
        }
    }

    /// The operations computed array by array, and the others block by block.
    fn elementwise(&self, entry: &Entry, grid: Grid) -> Values {
        // An operand read twice is computed once.
        let mut filled: Vec<(usize, Values)> = Vec::new();
        let mut operand = |node: usize| {
            if let Some((_, values)) = filled.iter().find(|f| f.0 == node) {
                return values.clone();
            }
            let values = self.fill(node, grid, entry.axes);
            filled.push((node, values.clone()));
            values
        };
        match entry.node {
            Node::Constant(value) | Node::Neutral(value, _) => Rc::new(vec![value; grid.len()]),
            Node::Beardifier => Rc::new(match self.ground {
                None => vec![0.0; grid.len()],
                Some(ground) => (0..grid.len()).map(|i| ground(grid.block(i))).collect(),
            }),
            // A node with one operand writes over it.
            Node::Same(input) => self.fill(input, grid, entry.axes),
            Node::Unary(op, input) => map(self.fill(input, grid, entry.axes), |v| op.apply(v)),
            Node::Binary {
                op, left, right, ..
            } => {
                let a = self.fill(left, grid, entry.axes);
                if left == right {
                    return map(a, |v| op.over_volume(v, v));
                }
                let b = self.fill(right, grid, entry.axes);
                zip(a, &b, |a, b| op.over_volume(a, b))
            }
            Node::WithConstant { op, input, value } => {
                map(self.fill(input, grid, entry.axes), |v| {
                    op.with_constant(v, value, true)
                })
            }
            Node::Clamp { input, min, max } => map(self.fill(input, grid, entry.axes), |v| {
                java_min(max, java_max(v, min))
            }),
            Node::Lerp {
                alpha,
                first: first_node,
                second: second_node,
            } => {
                let alpha = operand(alpha);
                // An end that no block reads is not computed.
                let first = alpha.iter().any(|&a| a != 1.0);
                let first = first.then(|| operand(first_node));
                let second = alpha.iter().any(|&a| a != 0.0);
                let second = second.then(|| operand(second_node));
                let values = (0..grid.len()).map(|i| {
                    let end = |values: &Option<Values>| values.as_ref().map_or(0.0, |v| v[i]);
                    lerp(alpha[i], || end(&first), || end(&second))
                });
                Rc::new(values.collect())
            }
            Node::RangeChoice {
                input,
                min,
                max,
                inside: inside_node,
                outside: outside_node,
            } => {
                let input = operand(input);
                let within = |v: f32| v >= min && v < max;
                let inside = input.iter().any(|&v| within(v));
                let inside = inside.then(|| operand(inside_node));
                let outside = input.iter().any(|&v| !within(v));
                let outside = outside.then(|| operand(outside_node));
                // What the list still holds would have to be copied before being written.
                filled.clear();
                match (inside, outside) {
                    (Some(mut inside), Some(outside)) => {
                        let values = Rc::make_mut(&mut inside).iter_mut();
                        for ((a, &b), &v) in values.zip(&*outside).zip(&*input) {
                            *a = if within(v) { *a } else { b };
                        }
                        inside
                    }
                    (Some(values), None) | (None, Some(values)) => values,
                    (None, None) => Values::default(),
                }
            }
            Node::Noise {
                noise,
                xz_scale,
                y_scale,
            } => Rc::new(self.graph.noises[noise].fill(&grid.coordinates(), xz_scale, y_scale)),
            Node::Blended(noise) => Rc::new(self.graph.blended[noise].fill(&grid.coordinates())),
            _ => self.block_by_block(entry, grid),
        }
    }

    /// The other operations, one block at a time.
    fn block_by_block(&self, entry: &Entry, grid: Grid) -> Values {
        // The children are computed when first read: a branch never taken is not.
        let children: RefCell<Vec<(usize, Values)>> = RefCell::default();
        let child = |node: usize, i: usize| {
            let known = children
                .borrow()
                .iter()
                .find(|c| c.0 == node)
                .map(|c| c.1[i]);
            known.unwrap_or_else(|| {
                let values = self.fill(node, grid, entry.axes);
                let value = values[i];
                children.borrow_mut().push((node, values));
                value
            })
        };
        let values = (0..grid.len())
            .map(|i| {
                let at = |node: usize| child(node, i);
                self.graph.compute(entry, grid.block(i), true, &at)
            })
            .collect();
        Rc::new(values)
    }

    /// `PolymorphicUpscaler.doUpscale`: along `x`, then `z`, then `y`. Its sums along
    /// `y` are written `v0 + step × y`, unlike those of the value at a point.
    fn upscale(&self, input: usize, grid: Grid, cell: [i32; 3], linear: bool, axes: u8) -> Values {
        let plans: [Option<Plan>; 3] = std::array::from_fn(|a| {
            Plan::new(grid.min[a], grid.size[a], grid.step[a], cell[a], linear)
        });
        let [Some(px), Some(py), Some(pz)] = plans else {
            return self.upscale_every_block(input, grid, cell, linear, axes);
        };
        let plans = [px, py, pz];
        if plans.iter().all(|p| p.cell == 1 && p.offset == 0) {
            return self.fill(input, grid, axes);
        }
        let corners = Grid {
            min: std::array::from_fn(|a| plans[a].min),
            size: std::array::from_fn(|a| plans[a].count),
            step: std::array::from_fn(|a| plans[a].step),
        };
        let values = self.fill(input, corners, axes);
        let [px, py, pz] = &plans;
        let weighted = |plan: &Plan, within: i32, a: f32, b: f32| {
            let alpha = within as f32 / plan.cell as f32;
            (1.0 - alpha) * a + alpha * b
        };
        let stepped = |plan: &Plan, within: i32, a: f32, b: f32| {
            a + (b - a) * (1.0 / plan.cell as f32) * within as f32
        };
        let column = |x, z| &values[corners.index([x, 0, z])..][..corners.size[1]];
        // Along `y`, the corners of one column of blocks.
        let mut line = vec![0.0; corners.size[1]];
        let mut output = Vec::with_capacity(grid.len());
        for x in 0..grid.size[0] {
            let (x0, x1, dx) = px.around(x);
            for z in 0..grid.size[2] {
                let (z0, z1, dz) = pz.around(z);
                let along_x = |z| {
                    let (first, second) = (column(x0, z), column(x1, z));
                    move |y: usize| {
                        if px.linear {
                            weighted(px, dx, first[y], second[y])
                        } else {
                            first[y]
                        }
                    }
                };
                let (before, after) = (along_x(z0), along_x(z1));
                for (y, value) in line.iter_mut().enumerate() {
                    *value = match (pz.linear, py.linear) {
                        (true, true) => weighted(pz, dz, before(y), after(y)),
                        (true, false) => stepped(pz, dz, before(y), after(y)),
                        (false, _) => before(y),
                    };
                }
                // Then the whole column, one run of blocks between two corners at a time.
                let mut y = 0;
                while y < grid.size[1] {
                    let (y0, y1, dy) = py.around(y);
                    let run = (py.cell - dy).min((grid.size[1] - y) as i32);
                    let first = line[y0];
                    if py.linear {
                        let step = (line[y1] - first) * (1.0 / py.cell as f32);
                        output.extend((dy..dy + run).map(|within| first + step * within as f32));
                    } else {
                        output.extend((dy..dy + run).map(|_| first));
                    }
                    y += run as usize;
                }
            }
        }
        Rc::new(output)
    }

    /// `sampleAndUpscaleFallback`: every block between the first and the last of `grid`
    /// is computed, then those of the grid are kept.
    fn upscale_every_block(
        &self,
        input: usize,
        grid: Grid,
        cell: [i32; 3],
        linear: bool,
        axes: u8,
    ) -> Values {
        let apart = grid.step.map(|step| step.unsigned_abs() as usize);
        let blocks = Grid {
            min: grid.min,
            size: std::array::from_fn(|a| grid.size[a].saturating_sub(1) * apart[a] + 1),
            step: [1; 3],
        };
        let values = self.upscale(input, blocks, cell, linear, axes);
        let kept = (0..grid.len()).map(|i| {
            let position = grid.position(i);
            values[blocks.index(std::array::from_fn(|a| position[a] * apart[a]))]
        });
        Rc::new(kept.collect())
    }
}

/// `operation` on each value, in place unless someone else holds them.
fn map(mut values: Values, operation: impl Fn(f32) -> f32) -> Values {
    for value in Rc::make_mut(&mut values) {
        *value = operation(*value);
    }
    values
}

/// `operation` on each pair of values, written over the first.
fn zip(mut left: Values, right: &[f32], operation: impl Fn(f32, f32) -> f32) -> Values {
    for (a, &b) in Rc::make_mut(&mut left).iter_mut().zip(right) {
        *a = operation(*a, b);
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every small axis: aligned or not, steps which divide the cells or not.
    #[test]
    fn every_small_axis_keeps_its_plan() {
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |value: i64| {
            digest = (digest ^ value as u64).wrapping_mul(0x0100_0000_01b3);
        };
        for (min, size) in (-20..20).flat_map(|min| (1..24).map(move |size| (min, size))) {
            for (step, cell) in (1..17).flat_map(|step| (1..17).map(move |cell| (step, cell))) {
                for linear in [false, true] {
                    let Some(plan) = Plan::new(min, size, step, cell, linear) else {
                        mix(-1);
                        continue;
                    };
                    for value in [plan.min, plan.step, plan.offset, plan.cell] {
                        mix(i64::from(value));
                    }
                    mix(plan.count as i64);
                    mix(i64::from(plan.linear));
                }
            }
        }
        assert_eq!(digest, 0xb881_9b21_e59c_1f0f, "{digest:#x}");
    }
}
