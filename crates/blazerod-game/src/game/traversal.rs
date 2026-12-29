//! The cells a box encounters going from one point to another
//! (`BlockGetter.forEachBlockIntersectedBetween`).
//!
//! Vanilla's traversal is approximate: it follows a corner chosen from the direction, and leaves
//! out cells that the box does sweep. The fall depends on it, so it is reproduced.

use crate::collision::Bounds;

/// Below this squared length, only the cells at the arrival are read.
const STILL: f64 = 1.0e-5 * 1.0e-5;

/// Calls `visit` on the cells encountered by the box that arrives at `at_target` after the path
/// `travel`, with the step of the path it is met at (`iteration`). A cell may be visited several
/// times; within a step, order does not matter.
pub(super) fn intersected(
    travel: [f64; 3],
    at_target: Bounds,
    visit: &mut impl FnMut([i32; 3], u32),
) {
    let Bounds { min, max } = at_target;
    let target = (cell(min), cell(max));
    if travel.iter().map(|d| d * d).sum::<f64>() < STILL {
        between(target.0, target.1, &mut |at| visit(at, 0));
        return;
    }
    let back = |corner: [f64; 3]| cell([0, 1, 2].map(|a| corner[a] - travel[a]));
    between(back(min), back(max), &mut |at| visit(at, 0));
    let steps = sweep(travel, at_target, visit);
    between(target.0, target.1, &mut |at| visit(at, steps + 1));
}

/// The cells the box covers each time the corner it follows enters one
/// (`addCollisionsAlongTravel`). Returns the number of those times.
fn sweep(travel: [f64; 3], at_target: Bounds, visit: &mut impl FnMut([i32; 3], u32)) -> u32 {
    let size = [0, 1, 2].map(|a| at_target.max[a] - at_target.min[a]);
    let toward = furthest_corner(travel);
    // The followed corner, at the arrival and at the start.
    let to = [0, 1, 2].map(|a| at_target.min[a] + 0.5 * size[a] + size[a] * 0.5 * toward[a]);
    let from = [0, 1, 2].map(|a| to[a] - travel[a]);
    let reach = [0, 1, 2].map(|a| size[a] * toward[a]);
    let mut step = 0;
    for entered in crossings(from, travel) {
        if let Some(opposite) = opposite_cell(entered, from, to, travel, reach) {
            step += 1;
            between(entered, opposite, &mut |at| visit(at, step));
        }
    }
    step
}

/// How a point moving along a segment meets the grid planes of one axis, in fractions of the
/// segment.
struct Planes {
    /// The cell it goes to at each plane: the next, the one before, or the same.
    stride: i32,
    /// Where it meets the next plane.
    due: f64,
    /// From one plane to the next.
    every: f64,
}

impl Planes {
    fn new(from: f64, travel: f64) -> Self {
        let past = from - from.floor();
        let (stride, every, ahead) = if travel > 0.0 {
            (1, travel.recip(), 1.0 - past)
        } else if travel == 0.0 {
            // Never due, unless the start is on a plane: once.
            (0, f64::MAX, past)
        } else {
            (-1, -travel.recip(), past)
        };
        Self {
            stride,
            due: every * ahead,
            every,
        }
    }
}

/// The cells a point going from `from` along `travel` crosses into, in order.
fn crossings(from: [f64; 3], travel: [f64; 3]) -> impl Iterator<Item = [i32; 3]> {
    let mut planes = [0, 1, 2].map(|a| Planes::new(from[a], travel[a]));
    let mut at = cell(from);
    std::iter::from_fn(move || {
        // The nearest plane; a later axis wins a tie: z, then y, then x.
        let mut axis = 0;
        for later in [1, 2] {
            if planes[later].due <= planes[axis].due {
                axis = later;
            }
        }
        let met = &mut planes[axis];
        (met.due <= 1.0).then(|| {
            met.due += met.every;
            at[axis] = at[axis].saturating_add(met.stride);
            at
        })
    })
}

/// The cell of the corner of the box opposite to the followed one, when that one has just
/// entered the cell `entered`: `None` if the path does not go in through a face.
fn opposite_cell(
    entered: [i32; 3],
    from: [f64; 3],
    to: [f64; 3],
    travel: [f64; 3],
    reach: [f64; 3],
) -> Option<[i32; 3]> {
    let low = entered.map(f64::from);
    let along = enters(from, to, low, low.map(|c| c + 1.0))?;
    Some(cell([0, 1, 2].map(|a| {
        // The point of entry, kept a margin inside the cell. Vanilla's margin is a float:
        // added to the integer, it gets rounded there.
        let least = f64::from(entered[a] as f32 + 1.0e-5_f32);
        let most = low[a] + 1.0 - f64::from(1.0e-5_f32);
        (from[a] + along * travel[a]).max(least).min(most) - reach[a]
    })))
}

/// The corner of the box that the traversal follows (`getFurthestCorner`), quirks included.
fn furthest_corner(travel: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = travel.map(|d| if d >= 0.0 { 1.0 } else { -1.0 });
    let length = travel.map(f64::abs);
    if length[0] <= length[1] && length[0] <= length[2] {
        [-x, -z, y]
    } else if length[1] <= length[2] {
        [z, -y, -x]
    } else {
        [-y, x, -z]
    }
}

/// The fraction of the segment from `from` to `to` covered when it enters the box through a face,
/// before its end (`AABB.getDirection`).
pub(super) fn enters(from: [f64; 3], to: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f64> {
    let by = [0, 1, 2].map(|a| to[a] - from[a]);
    (0..3)
        .filter_map(|a| {
            if by[a].abs() <= 1.0e-7 {
                return None;
            }
            let face = if by[a] > 0.0 { min[a] } else { max[a] };
            let along = (face - from[a]) / by[a];
            let within = |b: usize| {
                let at = from[b] + along * by[b];
                min[b] - 1.0e-7 < at && at < max[b] + 1.0e-7
            };
            (0.0 < along && along < 1.0 && within((a + 1) % 3) && within((a + 2) % 3))
                .then_some(along)
        })
        .min_by(f64::total_cmp)
}

fn cell(position: [f64; 3]) -> [i32; 3] {
    position.map(|c| c.floor() as i32)
}

/// All the cells between two corners, bounds included.
fn between(a: [i32; 3], b: [i32; 3], visit: &mut impl FnMut([i32; 3])) {
    let [x, y, z] = [0, 1, 2].map(|i| a[i].min(b[i])..=a[i].max(b[i]));
    for x in x {
        for y in y.clone() {
            for z in z.clone() {
                visit([x, y, z]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_approximate_walk_of_vanilla_skips_a_cell_the_box_sweeps() {
        // Going down from (2.056; -0.352; -1.363) to (1.484; -0.852; -1.107), the box overlaps the
        // cell (2, 0, -1) on the way, which vanilla does not read.
        let travel = [-0.572, -0.5, 0.256];
        let feet = [1.484, -0.852, -1.107];
        let mut seen = Vec::new();
        intersected(travel, Bounds::player(feet, 1.8), &mut |at, _| {
            seen.push(at)
        });
        assert!(seen.contains(&[1, 0, -2]) && seen.contains(&[2, 0, -2]));
        assert!(!seen.contains(&[2, 0, -1]));
    }

    /// What `sweep` visits for a cube of side `side` whose followed corner starts at `start`:
    /// for each step, its cells.
    fn swept(start: [f64; 3], travel: [f64; 3], side: f64) -> Vec<Vec<[i32; 3]>> {
        let toward = furthest_corner(travel);
        let min = [0, 1, 2].map(|a| start[a] + travel[a] - 0.5 * side * (toward[a] + 1.0));
        let max = min.map(|c| c + side);
        let mut seen = Vec::new();
        let steps = sweep(travel, Bounds { min, max }, &mut |at, step| {
            seen.push((step, at))
        });
        seen.sort_unstable();
        seen.dedup();
        (1..=steps)
            .map(|step| {
                let of = seen.iter().filter(|(at, _)| *at == step);
                of.map(|&(_, cell)| cell).collect()
            })
            .collect()
    }

    /// The boxes of cells of each step, in order.
    #[test]
    fn a_tie_goes_to_the_later_axis_and_each_step_covers_its_cells() {
        type Case = ([f64; 3], [f64; 3], &'static [([i32; 3], [i32; 3])]);
        const CASES: &[Case] = &[
            // Through an edge, two planes at once: each pair of axes, both ways.
            (
                [0.5, 0.5, 0.5],
                [1.0, 1.0, 0.0],
                &[([0, 0, 0], [1, 1, 1]), ([1, 0, 0], [1, 1, 1])],
            ),
            (
                [0.5, 0.5, 0.5],
                [1.0, 0.0, 1.0],
                &[([0, 0, 1], [0, 1, 1]), ([0, 0, 1], [1, 1, 1])],
            ),
            (
                [0.5, 0.5, 0.5],
                [0.0, 1.0, 1.0],
                &[([0, 0, 0], [1, 1, 1]), ([0, 1, 0], [1, 1, 1])],
            ),
            (
                [0.5, 0.5, 0.5],
                [-1.0, -1.0, 0.0],
                &[([-1, -1, 0], [0, 0, 1]), ([-1, -1, 0], [-1, 0, 1])],
            ),
            (
                [0.5, 0.5, 0.5],
                [-1.0, 0.0, -1.0],
                &[([0, 0, -1], [0, 1, -1]), ([-1, 0, -1], [0, 1, -1])],
            ),
            (
                [0.5, 0.5, 0.5],
                [0.0, -1.0, -1.0],
                &[([0, -1, -1], [1, 0, 0]), ([0, -1, -1], [1, -1, 0])],
            ),
            (
                [0.5, 0.5, 0.5],
                [1.0, -1.0, 0.0],
                &[([0, -1, 0], [0, -1, 1]), ([0, -1, 0], [1, -1, 1])],
            ),
            // Through a vertex.
            (
                [0.5, 0.5, 0.5],
                [1.0, 1.0, 1.0],
                &[
                    ([0, 0, 0], [1, 1, 1]),
                    ([0, 1, 0], [1, 1, 1]),
                    ([1, 1, 0], [1, 1, 1]),
                ],
            ),
            (
                [0.5, 0.5, 0.5],
                [-1.0, -1.0, -1.0],
                &[
                    ([-1, -1, -1], [0, 0, 0]),
                    ([-1, -1, -1], [0, -1, 0]),
                    ([-1, -1, -1], [-1, -1, 0]),
                ],
            ),
            // Negative coordinates, several planes of an axis, a still axis on a plane.
            (
                [-0.25, -0.5, 1.0],
                [-2.0, -1.0, 0.0],
                &[
                    ([-2, -1, 1], [-2, -1, 1]),
                    ([-2, -2, 1], [-2, -1, 1]),
                    ([-3, -2, 1], [-3, -1, 1]),
                ],
            ),
            (
                [2.0, 0.3, -1.6],
                [-1.3, 2.2, -0.7],
                &[
                    ([1, 1, -3], [2, 1, -2]),
                    ([1, 1, -3], [1, 2, -3]),
                    ([0, 1, -3], [1, 2, -3]),
                    ([0, 2, -3], [1, 2, -3]),
                ],
            ),
        ];
        for &(start, travel, boxes) in CASES {
            let expected: Vec<Vec<[i32; 3]>> = boxes
                .iter()
                .map(|&(low, high)| {
                    let mut cells = Vec::new();
                    between(low, high, &mut |cell| cells.push(cell));
                    cells
                })
                .collect();
            assert_eq!(swept(start, travel, 0.5), expected, "{start:?} {travel:?}");
        }
    }

    /// The margins inside a cell: seen with a box a block wide, and past 2^24, where the one on
    /// the low side, rounded to an `f32`, moves the point of entry by a whole block.
    #[test]
    fn the_point_of_entry_is_kept_inside_the_cell() {
        for (x, side, boxes) in [
            (
                0.5,
                1.0,
                &[([0, 0, 0], [1, 1, 1]), ([1, 0, 0], [2, 1, 1])][..],
            ),
            (
                16_777_218.5,
                0.5,
                &[
                    ([16777218, 0, 0], [16777219, 1, 1]),
                    ([16777219, 0, 0], [16777220, 1, 1]),
                ][..],
            ),
        ] {
            let expected: Vec<Vec<[i32; 3]>> = boxes
                .iter()
                .map(|&(low, high)| {
                    let mut cells = Vec::new();
                    between(low, high, &mut |cell| cells.push(cell));
                    cells
                })
                .collect();
            assert_eq!(swept([x, 0.5, 0.5], [1.0, 1.0, 0.0], side), expected, "{x}");
        }
    }

    /// `cargo test --release -p blazerod-game --lib sweep_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure"]
    #[allow(clippy::print_stdout, reason = "the measures are its result")]
    fn sweep_cost() {
        use std::hint::black_box;
        let feet = [10.3, 64.0, -7.8];
        for (name, travel) in [
            ("walk", [0.2, 0.0, 0.08]),
            ("sprint jump", [0.3, 0.42, 0.21]),
            ("fall", [0.0, -3.0, 0.0]),
            ("glide", [1.6, -0.7, 1.1]),
        ] {
            const ROUNDS: u32 = 200_000;
            let mut cells = 0_u64;
            let start = std::time::Instant::now();
            for _ in 0..ROUNDS {
                intersected(
                    black_box(travel),
                    Bounds::player(black_box(feet), 1.8),
                    &mut |at, step| cells += u64::from(step) + u64::from(at[0] as u8),
                );
            }
            let nanos = start.elapsed().as_secs_f64() * 1e9 / f64::from(ROUNDS);
            black_box(cells);
            println!("{name}: {nanos:.1} ns");
        }
    }
}
