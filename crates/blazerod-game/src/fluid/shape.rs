//! Whether the shapes of two blocks let a fluid through their common face
//! (`FlowingFluid.canPassThroughWall`, `Shapes.mergedFaceOccludes`).

use blazerod_data::{Aabb, Block, BlockState};

use crate::block::Direction;
use crate::collision::{EPSILON, offset};

/// `getCollisionShape` with no entity: powder snow lets through, scaffolding is whole.
fn boxes(state: BlockState, [x, _, z]: [i32; 3]) -> impl Iterator<Item = Aabb> + Clone {
    let boxes = match state.block() {
        Block::POWDER_SNOW => &[],
        _ => state.collision_shape(),
    };
    let by = offset(state, x, z);
    boxes.iter().map(move |b| {
        let mut b = *b;
        for axis in 0..3 {
            b[axis] += by[axis];
            b[axis + 3] += by[axis];
        }
        b
    })
}

/// The whole cube, the only shape which `Shapes.block()` is.
fn whole(state: BlockState) -> bool {
    state.block() != Block::POWDER_SNOW && state.collision_grid().full_block
}

/// Whether a fluid goes from the block at `pos` to its neighbour at `to`, towards `direction`.
pub(crate) fn passes(
    pos: [i32; 3],
    state: BlockState,
    direction: Direction,
    to_pos: [i32; 3],
    next: BlockState,
) -> bool {
    // Nearly always air against air or water, or against stone.
    let bare = |s: BlockState| s.collision_shape().is_empty();
    if bare(state) && bare(next) {
        return true;
    }
    if whole(next) || whole(state) {
        return false;
    }
    let (from, to) = (boxes(state, pos), boxes(next, to_pos));
    if from.clone().next().is_none() && to.clone().next().is_none() {
        return true;
    }
    let axis = match direction {
        Direction::West | Direction::East => 0,
        Direction::Down | Direction::Up => 1,
        Direction::North | Direction::South => 2,
    };
    let from = (from, planes(state, pos, axis));
    let to = (to, planes(next, to_pos, axis));
    let forward = matches!(
        direction,
        Direction::Up | Direction::South | Direction::East
    );
    let (first, second) = if forward { (from, to) } else { (to, from) };
    !covers(
        &face(first.0, first.1, axis, true),
        &face(second.0, second.1, axis, false),
    )
}

/// The first and last cells of the grid of the shape along `axis`, where it is.
fn planes(state: BlockState, [x, _, z]: [i32; 3], axis: usize) -> [[f64; 2]; 2] {
    let planes = state.collision_grid().planes[axis];
    let by = offset(state, x, z)[axis];
    let cell = |from: usize| {
        let at = |i: usize| planes.get(i).map_or(0.0, |plane| plane + by);
        [at(from), at(from + 1)]
    };
    [cell(0), cell(planes.len().saturating_sub(2))]
}

/// The rectangles of a shape on the face of its cell, at the top or the bottom of `axis`: nothing
/// unless the shape ends exactly there. As vanilla slices it, they are those of the last or first
/// cell of its grid, which a moved shape has beyond the face.
fn face(
    boxes: impl Iterator<Item = Aabb> + Clone,
    cells: [[f64; 2]; 2],
    axis: usize,
    top: bool,
) -> Vec<[f64; 4]> {
    let (edge, at) = if top { (1.0, axis + 3) } else { (0.0, axis) };
    let furthest = boxes.clone().map(|b| b[at]);
    let furthest = match top {
        true => furthest.fold(f64::NEG_INFINITY, f64::max),
        false => furthest.fold(f64::INFINITY, f64::min),
    };
    if (furthest - edge).abs() > EPSILON {
        return Vec::new();
    }
    let [low, high] = cells[usize::from(top)];
    let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
    boxes
        .filter(|b| b[axis] <= low + EPSILON && b[axis + 3] >= high - EPSILON)
        .map(|b| [b[u], b[v], b[u + 3], b[v + 3]])
        .collect()
}

/// Whether the rectangles of the two faces together leave nothing of the unit square.
fn covers(first: &[[f64; 4]], second: &[[f64; 4]]) -> bool {
    let all = || first.iter().chain(second);
    if all().next().is_none() {
        return false;
    }
    let cuts = |from: usize| {
        let mut cuts: Vec<f64> = all().flat_map(|r| [r[from], r[from + 2]]).collect();
        cuts.extend([0.0, 1.0]);
        cuts.retain(|c| (0.0..=1.0).contains(c));
        cuts.sort_unstable_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() <= EPSILON);
        cuts
    };
    let (us, vs) = (cuts(0), cuts(1));
    us.windows(2).all(|u| {
        vs.windows(2).all(|v| {
            let (u, v) = ((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0);
            all().any(|r| r[0] < u && u < r[2] && r[1] < v && v < r[3])
        })
    })
}
