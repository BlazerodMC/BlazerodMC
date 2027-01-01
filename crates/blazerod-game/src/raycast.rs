//! `BlockGetter.clip`: the first block a line meets, by the shape a player points at.

use blazerod_data::{Aabb, Block, BlockState, Fluid, properties};

use crate::block::Direction;
use crate::collision::{BlockView, outline_offset, parts};

pub(crate) struct Hit {
    pub pos: [i32; 3],
    pub face: Direction,
    /// How far along the line, from 0 to 1.
    pub along: f64,
}

/// The hit of the line from `from` to `to`, which also stops at a fluid source with `sources`.
/// A chunk which is not there is empty.
pub(crate) fn clip<V: BlockView>(
    view: &V,
    from: [f64; 3],
    to: [f64; 3],
    sources: bool,
) -> Option<Hit> {
    let meets = |cell| meets(view, cell, from, to, sources);
    walk(from, to, meets).map(|(pos, (along, face))| Hit { pos, face, along })
}

/// How far along the line from `from` to `to` the first collision shape is met, from 0 to 1
/// (`ClipContext.Block.COLLIDER`).
pub(crate) fn clip_colliders<V: BlockView>(view: &V, from: [f64; 3], to: [f64; 3]) -> Option<f64> {
    clip_collider(view, from, to).map(|hit| hit.1)
}

/// [`clip_colliders`] by what is seen (`ClipContext.Block.VISUAL`): glass and bars hide nothing.
pub(crate) fn clip_visual<V: BlockView>(view: &V, from: [f64; 3], to: [f64; 3]) -> Option<f64> {
    let meets = |cell @ [x, y, z]: [i32; 3]| {
        let state = view.block_state(x, y, z)?;
        let shape = match state.block().class() {
            "TransparentBlock"
            | "StainedGlassBlock"
            | "TintedGlassBlock"
            | "WaterloggedTransparentBlock"
            | "WeatheringCopperGrateBlock"
            | "IronBarsBlock"
            | "StainedGlassPaneBlock"
            | "WeatheringCopperBarsBlock"
            | "PowderSnowBlock" => {
                return None;
            }
            "MudBlock" | "SoulSandBlock" => &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]][..],
            "FenceBlock" | "SnowLayerBlock" => state.outline_shape(),
            _ => state.collision_shape(),
        };
        let by = outline_offset(state, x, z);
        clip_shape(shape.iter().map(|b| moved(*b, by)), cell, from, to)
    };
    walk(from, to, meets).map(|(_, (along, _))| along)
}

/// [`clip_colliders`] with the block met.
pub(crate) fn clip_collider<V: BlockView>(
    view: &V,
    from: [f64; 3],
    to: [f64; 3],
) -> Option<([i32; 3], f64)> {
    clip_collider_face(view, from, to).map(|(pos, along, _)| (pos, along))
}

/// [`clip_collider`] with the face by which the block is entered.
fn clip_collider_face<V: BlockView>(
    view: &V,
    from: [f64; 3],
    to: [f64; 3],
) -> Option<([i32; 3], f64, Direction)> {
    let meets = |cell @ [x, y, z]: [i32; 3]| {
        let state = view.block_state(x, y, z)?;
        let shaped = parts(view, cell, state).into_iter().flatten();
        let boxes = shaped.flat_map(|(state, by)| {
            let shape = state.collision_shape().iter();
            shape.map(move |b| moved(*b, by))
        });
        clip_shape(boxes, cell, from, to)
    };
    walk(from, to, meets).map(|(pos, (along, face))| (pos, along, face))
}

/// What [`clip_including_border`] meets: a block, or the world border.
pub(crate) struct Stop {
    pub(crate) cell: [i32; 3],
    /// Where the line is stopped.
    pub(crate) at: [f64; 3],
    /// The face entered, or at the border the way of the line (`getApproximateNearest`).
    pub(crate) face: Direction,
    pub(crate) border: bool,
}

/// [`clip_collider`] for what the world border stops too (`clipIncludingBorder`). A line which
/// starts outside leaves freely.
pub(crate) fn clip_including_border<V: BlockView>(
    view: &V,
    from: [f64; 3],
    to: [f64; 3],
) -> Option<Stop> {
    let block = clip_collider_face(view, from, to).map(|(cell, along, face)| Stop {
        cell,
        at: std::array::from_fn(|a| from[a] + along * (to[a] - from[a])),
        face,
        border: false,
    });
    let Some([west, north, east, south]) = view.border() else {
        return block;
    };
    let within = |[x, _, z]: [f64; 3]| x >= west && x < east && z >= north && z < south;
    let end = block.as_ref().map_or(to, |stop| stop.at);
    if !within(from) || within(end) {
        return block;
    }
    let short = f64::from(1.0e-5_f32);
    let [x, y, z] = end;
    let at = [
        x.max(west).min(east - short),
        y,
        z.max(north).min(south - short),
    ];
    Some(Stop {
        cell: at.map(|c| c.floor() as i32),
        at,
        // The way to the end of the line, before it is brought within.
        face: nearest(std::array::from_fn(|a| end[a] - from[a])),
        border: true,
    })
}

/// How far along the line from `from` to `to` the box from `min` to `max` is met.
pub(crate) fn clip_box(min: [f64; 3], max: [f64; 3], from: [f64; 3], to: [f64; 3]) -> Option<f64> {
    let [a, b, c] = min;
    let [d, e, f] = max;
    let one = std::iter::once([a, b, c, d, e, f]);
    clip_shape(one, [0; 3], from, to).map(|hit| hit.0)
}

/// How far along the line the box is entered (`AABB.clip`): unlike [`clip_box`], nothing for a
/// line which starts inside it.
pub(crate) fn enter_box(min: [f64; 3], max: [f64; 3], from: [f64; 3], to: [f64; 3]) -> Option<f64> {
    let [a, b, c] = min;
    let [d, e, f] = max;
    let diff = std::array::from_fn(|i| to[i] - from[i]);
    let one = std::iter::once([a, b, c, d, e, f]);
    entry(one, [0.0; 3], from, diff).map(|hit| hit.0)
}

/// The cells the line crosses, in order, until `meets` finds something in one.
fn walk<T>(
    from: [f64; 3],
    to: [f64; 3],
    mut meets: impl FnMut([i32; 3]) -> Option<T>,
) -> Option<([i32; 3], T)> {
    if from == to {
        return None;
    }
    let start: [f64; 3] = std::array::from_fn(|i| from[i] - 1e-7 * (to[i] - from[i]));
    let end: [f64; 3] = std::array::from_fn(|i| to[i] - 1e-7 * (from[i] - to[i]));
    let mut cell = start.map(|c| c.floor() as i32);
    let step: [i32; 3] = std::array::from_fn(|i| {
        let d = end[i] - start[i];
        i32::from(d > 0.0) - i32::from(d < 0.0)
    });
    let delta: [f64; 3] = std::array::from_fn(|i| match step[i] {
        0 => f64::MAX,
        sign => f64::from(sign) / (end[i] - start[i]),
    });
    let mut next: [f64; 3] = std::array::from_fn(|i| {
        let into = start[i] - start[i].floor();
        delta[i] * if step[i] > 0 { 1.0 - into } else { into }
    });
    loop {
        if let Some(found) = meets(cell) {
            return Some((cell, found));
        }
        if next.iter().all(|&t| t > 1.0) {
            return None;
        }
        let [x, y, z] = next;
        let axis = match () {
            () if x < y && x < z => 0,
            () if x >= y && y < z => 1,
            () => 2,
        };
        cell[axis] = cell[axis].saturating_add(step[axis]);
        next[axis] += delta[axis];
    }
}

/// The box `b` of a shape, moved by the offset of its block.
fn moved(mut b: Aabb, by: [f64; 3]) -> Aabb {
    for axis in 0..3 {
        b[axis] += by[axis];
        b[axis + 3] += by[axis];
    }
    b
}

/// The face by which the line meets what `cell` holds: the block before its fluid on a tie.
fn meets<V: BlockView>(
    view: &V,
    cell: [i32; 3],
    from: [f64; 3],
    to: [f64; 3],
    sources: bool,
) -> Option<(f64, Direction)> {
    let [x, y, z] = cell;
    let state = view.block_state(x, y, z)?;
    let by = outline_offset(state, x, z);
    let boxes = state.outline_shape().iter().map(|b| moved(*b, by));
    let mut block = clip_shape(boxes, cell, from, to);
    // `clipWithInteractionOverride`: some blocks give the face of another shape, met sooner.
    if let Some((far, face)) = &mut block
        && let Some(inside) = clip_shape(interaction_boxes(state), cell, from, to)
        && inside.0 < *far
    {
        *face = inside.1;
    }
    let fluid = fluid_box(view, cell, state).filter(|_| sources);
    let fluid = clip_shape(fluid.into_iter(), cell, from, to);
    match (block, fluid) {
        (Some(block), Some(fluid)) => Some(if block.0 <= fluid.0 { block } else { fluid }),
        (block, fluid) => block.or(fluid),
    }
}

/// `getInteractionShape` of the few blocks which have one.
fn interaction_boxes(state: BlockState) -> impl Iterator<Item = Aabb> + Clone {
    const WHOLE: Aabb = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let block = state.block();
    let boxes = match block {
        Block::SCAFFOLDING | Block::COMPOSTER => [Some(WHOLE), None],
        Block::CAULDRON
        | Block::WATER_CAULDRON
        | Block::LAVA_CAULDRON
        | Block::POWDER_SNOW_CAULDRON => [Some([0.125, 0.25, 0.125, 0.875, 1.0, 0.875]), None],
        Block::HOPPER => {
            let spout = state
                .get(properties::FACING)
                .and_then(|facing| match facing {
                    properties::Facing::North => Some([0.375, 0.5, 0.0, 0.625, 0.625, 0.25]),
                    properties::Facing::South => Some([0.375, 0.5, 0.75, 0.625, 0.625, 1.0]),
                    properties::Facing::West => Some([0.0, 0.5, 0.375, 0.25, 0.625, 0.625]),
                    properties::Facing::East => Some([0.75, 0.5, 0.375, 1.0, 0.625, 0.625]),
                    _ => None,
                });
            [Some([0.125, 0.6875, 0.125, 0.875, 1.0, 0.875]), spout]
        }
        _ => [None, None],
    };
    boxes.into_iter().flatten()
}

/// The shape of a fluid source, which fills its cell under the same fluid.
fn fluid_box<V: BlockView>(view: &V, [x, y, z]: [i32; 3], state: BlockState) -> Option<Aabb> {
    let fluid = state.fluid();
    if fluid == Fluid::EMPTY || state.fluid_amount() != 8 || state.fluid_falling() {
        return None;
    }
    let above = view.block_state(x, y.saturating_add(1), z);
    let same = above.unwrap_or_else(|| Block::AIR.default_state()).fluid() == fluid;
    let height = if same { 1.0 } else { f64::from(8.0_f32 / 9.0) };
    Some([0.0, 0.0, 0.0, 1.0, height, 1.0])
}

/// How far along the line a face of one of the `boxes` at `origin` is entered: nothing for a
/// line which only leaves them.
fn entry(
    boxes: impl Iterator<Item = Aabb>,
    origin: [f64; 3],
    from: [f64; 3],
    diff: [f64; 3],
) -> Option<(f64, Direction)> {
    let mut hit = None;
    let mut scale = 1.0;
    for b in boxes {
        for a in 0..3 {
            if diff[a].abs() <= 1e-7 {
                continue;
            }
            let towards = diff[a] > 0.0;
            let plane = origin[a] + b[if towards { a } else { a + 3 }];
            let s = (plane - from[a]) / diff[a];
            let within = |i: usize| {
                let at = from[i] + s * diff[i];
                origin[i] + b[i] - 1e-7 < at && at < origin[i] + b[i + 3] + 1e-7
            };
            if 0.0 < s && s < scale && within((a + 1) % 3) && within((a + 2) % 3) {
                scale = s;
                let faces = match a {
                    0 => [Direction::East, Direction::West],
                    1 => [Direction::Up, Direction::Down],
                    _ => [Direction::South, Direction::North],
                };
                hit = Some((s, faces[usize::from(towards)]));
            }
        }
    }
    hit
}

/// `VoxelShape.clip`: how far along the line the shape in `cell` is met, and by which face.
fn clip_shape(
    boxes: impl Iterator<Item = Aabb> + Clone,
    cell: [i32; 3],
    from: [f64; 3],
    to: [f64; 3],
) -> Option<(f64, Direction)> {
    let diff: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    if diff.iter().map(|d| d * d).sum::<f64>() < 1e-7 {
        return None;
    }
    let origin: [f64; 3] = std::array::from_fn(|i| f64::from(cell[i]));
    // A line which starts inside the shape meets it at once, seen from where it goes.
    let started: [f64; 3] = std::array::from_fn(|i| from[i] + diff[i] * 0.001 - origin[i]);
    let inside = |b: Aabb| (0..3).all(|i| b[i] <= started[i] && started[i] < b[i + 3]);
    if boxes.clone().any(inside) {
        return Some((0.001, nearest(diff).opposite()));
    }
    entry(boxes, origin, from, diff)
}

/// `Direction.getApproximateNearest`.
fn nearest(vector: [f64; 3]) -> Direction {
    let [x, y, z] = vector.map(|c| c as f32);
    let dots = [
        (Direction::Down, -y),
        (Direction::Up, y),
        (Direction::North, -z),
        (Direction::South, z),
        (Direction::West, -x),
        (Direction::East, x),
    ];
    let mut best = (Direction::North, f32::from_bits(1));
    for (direction, dot) in dots {
        if dot > best.1 {
            best = (direction, dot);
        }
    }
    best.0
}

#[cfg(test)]
mod tests;
