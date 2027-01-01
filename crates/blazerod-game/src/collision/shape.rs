//! What a block puts in the way: its boxes and its grid where it is, for whoever comes up against
//! it.

use std::sync::LazyLock;

use blazerod_data::{Aabb, Block, BlockState, properties};

use super::{Bounds, EPSILON};

/// Up to two states which make the shape of a cell, each with how far it is from it.
pub(crate) type Parts = [Option<(BlockState, [f64; 3])>; 2];

/// What makes the shape of the block `state` at `pos`: of a moving piston, what it has there.
pub(crate) fn parts(view: &(impl BlockView + ?Sized), pos: [i32; 3], state: BlockState) -> Parts {
    let [x, _, z] = pos;
    let placed = |state: BlockState, by: [f64; 3]| {
        let own = offset(state, x, z);
        (state, [0, 1, 2].map(|a| by[a] + own[a]))
    };
    if state.block() != Block::MOVING_PISTON {
        return [Some(placed(state, [0.0; 3])), None];
    }
    let moving = view.moving_shapes(pos);
    moving.map(|part| part.map(|(state, by)| placed(state, by)))
}

/// The blocks of a world.
pub trait BlockView {
    /// `None`: the chunk is not there; as in vanilla, nothing in it obstructs.
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState>;

    /// Whether a fluid may be in the cells from `low` to `high`: false spares reading them.
    fn may_hold_fluid(&self, _low: [i32; 3], _high: [i32; 3]) -> bool {
        true
    }

    /// The west, north, east and south edges of the world border, for what it stops.
    fn border(&self) -> Option<[f64; 4]> {
        None
    }

    /// `canSeeSky`: whether the full light of the sky reaches `pos`.
    /// The beds within `radius` blocks of `center`, the closest first; with `free`, only those
    /// nobody has claimed.
    fn beds(&self, _center: [i32; 3], _radius: i32, _free: bool) -> Vec<[i32; 3]> {
        Vec::new()
    }

    /// Whether villagers may claim the bed at `at`.
    fn bed_at(&self, at: [i32; 3]) -> bool {
        self.beds(at, 0, false).contains(&at)
    }

    /// The job sites nobody has claimed within `radius` blocks of `center`, the closest first:
    /// those of the profession `of`, or of any.
    fn job_sites(&self, _center: [i32; 3], _radius: i32, _of: Option<&str>) -> Vec<[i32; 3]> {
        Vec::new()
    }

    /// The name of the point of interest at `at`.
    fn site_at(&self, _at: [i32; 3]) -> Option<&'static str> {
        None
    }

    fn sees_sky(&self, _pos: [i32; 3]) -> bool {
        true
    }

    /// `getRawBrightness(pos, 0)`, the light plants ask for. Full where none is computed.
    fn brightness(&self, _x: i32, _y: i32, _z: i32) -> u8 {
        15
    }

    /// `getBrightness(LightLayer.BLOCK, pos)`, the light which melts. None where none is computed.
    fn block_light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
        0
    }

    /// `minecraft:gameplay/water_evaporates`, which melts icicles too.
    fn water_evaporates(&self) -> bool {
        false
    }

    /// The faces of `state` at `pos` which hold something up, a bit for each face and support:
    /// those of a moving piston are of what it carries.
    fn sturdy_faces(&self, _pos: [i32; 3], state: BlockState) -> u32 {
        state.sturdy_faces()
    }

    /// What the moving piston at `pos` has in the way, as it is kept beside the block. Nothing
    /// where none is kept.
    #[allow(private_interfaces)]
    fn moving_shapes(&self, _pos: [i32; 3]) -> Parts {
        [None; 2]
    }

    /// Whether a moving block is anywhere: only then is one looked for across the edges of an
    /// area.
    fn moves_blocks(&self) -> bool {
        false
    }

    /// What the comparator at `pos` was last left giving: it is kept beside the block.
    fn comparator_output(&self, _pos: [i32; 3]) -> u8 {
        0
    }

    /// Whether the jukebox at `pos` has a song on.
    fn song_playing(&self, _pos: [i32; 3]) -> bool {
        false
    }
}

/// What certain shapes ask of the entity.
#[derive(Debug, Clone, Copy, Default)]
pub struct Mover {
    /// The height of its feet before the movement.
    pub bottom: f64,
    /// The sneak key is held.
    pub sneaking: bool,
    pub fall_distance: f64,
    /// Leather boots are on: powder snow carries.
    pub snowshoes: bool,
}

/// A shape in its place.
#[derive(Debug, Clone, Copy)]
pub(super) struct Solid {
    boxes: &'static [Aabb],
    planes: [&'static [f64]; 3],
    /// The position-dependent offset, then the corner of the cell.
    offset: [f64; 3],
    corner: [f64; 3],
    full_block: bool,
}

/// Shape without offset, grid included.
type Shape = (&'static [Aabb], [&'static [f64]; 3], bool);

/// The bottom crossbar of a cantilevered scaffolding.
const SCAFFOLDING_BOTTOM: Shape = (
    &[[0.0, 0.0, 0.0, 1.0, 0.125, 1.0]],
    [
        &[0.0, 1.0],
        &[0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0],
        &[0.0, 1.0],
    ],
    false,
);

/// Powder snow under someone falling from high up.
const POWDER_SNOW_FALLING: Shape = (
    &[[0.0, 0.0, 0.0, 1.0, 0.9_f32 as f64, 1.0]],
    [&[0.0, 1.0], &[0.0, 0.9_f32 as f64], &[0.0, 1.0]],
    false,
);

fn stored(state: BlockState) -> Shape {
    let grid = state.collision_grid();
    (state.collision_shape(), grid.planes, grid.full_block)
}

/// The shape of `state` at height `y`, for `mover`. Without it, vanilla asks what would obstruct a
/// block placement (`withPosition`): scaffolding and powder snow are not included.
fn shape(state: BlockState, y: i32, mover: Option<Mover>) -> Option<Shape> {
    let Some(mover) = mover else {
        let passable = matches!(state.block(), Block::SCAFFOLDING | Block::POWDER_SNOW);
        return (!passable).then(|| stored(state));
    };
    // `isAbove`: the feet above the height `top` of the cell, within 1e-5.
    let above = |top: f64| mover.bottom > f64::from(y) + top - f64::from(1.0e-5_f32);
    match state.block() {
        Block::SCAFFOLDING if above(1.0) && !mover.sneaking => Some(stored(state)),
        Block::SCAFFOLDING => {
            let hanging = state.get(properties::DISTANCE) != Some(0)
                && state.get(properties::BOTTOM) == Some(true);
            (hanging && above(0.0)).then_some(SCAFFOLDING_BOTTOM)
        }
        Block::POWDER_SNOW if mover.fall_distance > 2.5 => Some(POWDER_SNOW_FALLING),
        Block::POWDER_SNOW => {
            let carries = mover.snowshoes && above(1.0) && !mover.sneaking;
            // Its own shape is empty: what carries is the whole cell.
            carries.then(|| stored(Block::STONE.default_state()))
        }
        _ => Some(stored(state)),
    }
}

/// `Mth.getSeed(x, 0, z)`.
fn seed(x: i32, z: i32) -> i64 {
    let seed = i64::from(x.wrapping_mul(3_129_871)) ^ i64::from(z).wrapping_mul(116_129_781);
    seed.wrapping_mul(seed)
        .wrapping_mul(42_317_861)
        .wrapping_add(seed.wrapping_mul(11))
        >> 16
}

/// `OffsetType.XZ`, at most `max` from the middle.
fn horizontal(seed: i64, max: f64) -> [f64; 3] {
    let along = |bits: i64| {
        let part = f64::from((bits & 15) as f32 / 15.0);
        ((part - 0.5) * 0.5).clamp(-max, max)
    };
    [along(seed), 0.0, along(seed >> 8)]
}

/// Where the outline of a block is moved to: some plants are also lowered (`OffsetType.XYZ`).
pub(crate) fn outline_offset(state: BlockState, x: i32, z: i32) -> [f64; 3] {
    if !state.outline_offset() {
        return [0.0; 3];
    }
    let block = state.block();
    // `getMaxHorizontalOffset` of the speleothems.
    let max = if matches!(block, Block::POINTED_DRIPSTONE | Block::SULFUR_SPIKE) {
        0.125
    } else {
        0.25
    };
    let seed = seed(x, z);
    let mut offset = horizontal(seed, max);
    let down: f32 = match block {
        Block::SHORT_GRASS | Block::FERN | Block::SHORT_DRY_GRASS | Block::TALL_DRY_GRASS => 0.2,
        Block::SMALL_DRIPLEAF => 0.1,
        _ => return offset,
    };
    let part = f64::from((seed >> 4 & 15) as f32 / 15.0);
    offset[1] = (part - 1.0) * f64::from(down);
    offset
}

/// `OffsetType.XZ` of the only offset blocks that have a collision: bamboo and dripstone.
pub(crate) fn offset(state: BlockState, x: i32, z: i32) -> [f64; 3] {
    if !state.collision_offset() {
        return [0.0; 3];
    }
    let max = if state.block() == Block::BAMBOO {
        0.25
    } else {
        0.125
    };
    horizontal(seed(x, z), max)
}

/// What a state puts in the way: nothing, a shape within its cell, or a shape that extends out of
/// it. None of those that depend on context or position extends out.
const EMPTY: u8 = 0;
const INSIDE: u8 = 1;
const OVERFLOWS: u8 = 2;
/// A moving piston: its shape is asked of the view, and may extend out.
const MOVING: u8 = 3;

fn kind(state: BlockState) -> u8 {
    if state.block() == Block::MOVING_PISTON {
        return MOVING;
    }
    if state.collision_shape().is_empty() && !state.block().dynamic_shape() {
        return EMPTY;
    }
    let out = |b: &Aabb| b[..3].iter().any(|&c| c < 0.0) || b[3..].iter().any(|&c| c > 1.0);
    if state.collision_shape().iter().any(out) {
        OVERFLOWS
    } else {
        INSIDE
    }
}

/// [`kind`] of each state, computed once: the [`gather`] loop reads dozens of them.
static KINDS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    (0..=u16::MAX)
        .map_while(BlockState::from_id)
        .map(kind)
        .collect()
});

/// An area and the cells that can obstruct it. Its obstacles, ordered by `z`, `y` then `x`, form
/// the list that vanilla iterates over.
#[derive(Debug, Clone, Copy)]
pub(super) struct Region {
    bounds: Bounds,
    /// The touched cells, and one more on each side for shapes that extend out.
    pub(super) first: [i32; 3],
    pub(super) last: [i32; 3],
}

impl Region {
    pub(super) fn new(bounds: Bounds) -> Self {
        let first = bounds
            .min
            .map(|c| ((c - EPSILON).floor() as i32).saturating_sub(1));
        let last = bounds
            .max
            .map(|c| ((c + EPSILON).floor() as i32).saturating_add(1));
        Self {
            bounds,
            first,
            last,
        }
    }

    /// The number of cells.
    pub(super) fn volume(&self) -> u64 {
        let side = |a: usize| (i64::from(self.last[a]) - i64::from(self.first[a]) + 1).max(0);
        (0..3).map(|a| side(a) as u64).product()
    }

    /// Calls `visit` on the obstacles of the cells from `from` to `to`, all within the area, in
    /// order, until it returns true.
    #[inline(always)]
    pub(super) fn walk_in(
        &self,
        view: &impl BlockView,
        mover: Option<Mover>,
        [from, to]: [[i32; 3]; 2],
        mut visit: impl FnMut([i32; 3], Solid) -> bool,
    ) -> bool {
        let Self { first, last, .. } = *self;
        // Read once, with edges skipped per row: this path is the one of every step.
        let kinds = &**KINDS;
        // Across a face, only what extends out; across an edge, only a moving block
        // (`BlockCollisions.computeNext`); across a corner, nothing.
        let outermost = if view.moves_blocks() { 2 } else { 1 };
        let edge = |c: i32, a: usize| u8::from(c == first[a] || c == last[a]);
        for z in from[2]..=to[2] {
            for y in from[1]..=to[1] {
                let outer = edge(z, 2) + edge(y, 1);
                if outer > outermost {
                    continue;
                }
                for x in from[0]..=to[0] {
                    let outer = outer + edge(x, 0);
                    if outer > outermost {
                        continue;
                    }
                    let cell = [x, y, z];
                    let Some(state) = view.block_state(x, y, z) else {
                        continue;
                    };
                    let kind = kinds[usize::from(state.id())];
                    if kind == EMPTY
                        || (outer == 1 && kind == INSIDE)
                        || (outer == 2 && kind != MOVING)
                    {
                        continue;
                    }
                    if kind == MOVING {
                        for (state, by) in parts(view, cell, state).into_iter().flatten() {
                            let solid = self.solid(mover, cell, state, by);
                            if solid.is_some_and(|solid| visit(cell, solid)) {
                                return true;
                            }
                        }
                        continue;
                    }
                    let solid = self.solid(mover, cell, state, offset(state, x, z));
                    if solid.is_some_and(|solid| visit(cell, solid)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The obstacle which `state`, `offset` away from the cell `cell`, makes in the area.
    #[inline(always)]
    fn solid(
        &self,
        mover: Option<Mover>,
        cell: [i32; 3],
        state: BlockState,
        offset: [f64; 3],
    ) -> Option<Solid> {
        let y = cell[1];
        let (boxes, planes, full_block) = shape(state, y, mover)?;
        let solid = Solid {
            boxes,
            planes,
            offset,
            corner: cell.map(f64::from),
            // Only where it fills its cell: a moving one does not.
            full_block: full_block && offset == [0.0; 3],
        };
        let region = self.bounds;
        let hit = if solid.full_block {
            (0..3).all(|a| region.min[a] < solid.corner[a] + 1.0 && region.max[a] > solid.corner[a])
        } else {
            solid.overlaps(region)
        };
        hit.then_some(solid)
    }
}

pub(super) fn gather(
    view: &impl BlockView,
    mover: Option<Mover>,
    region: Region,
    solids: &mut Vec<Solid>,
) {
    solids.clear();
    region.walk_in(view, mover, [region.first, region.last], |_, solid| {
        solids.push(solid);
        false
    });
}

impl Solid {
    pub(super) fn cell(&self) -> [i32; 3] {
        self.corner.map(|c| c as i32)
    }

    /// Its boxes, in the world.
    pub(super) fn world_boxes(&self) -> impl Iterator<Item = Bounds> {
        self.boxes.iter().map(|shape| Bounds {
            min: [0, 1, 2].map(|a| self.world(a, shape[a])),
            max: [0, 1, 2].map(|a| self.world(a, shape[a + 3])),
        })
    }

    pub(super) fn planes(&self, axis: usize) -> &'static [f64] {
        self.planes[axis]
    }

    /// A plane or a face of the shape, in world space.
    pub(super) fn world(&self, axis: usize, local: f64) -> f64 {
        local + self.offset[axis] + self.corner[axis]
    }

    fn side(&self, shape: &Aabb, axis: usize) -> (f64, f64) {
        (
            self.world(axis, shape[axis]),
            self.world(axis, shape[axis + 3]),
        )
    }

    /// One of the boxes and `bounds` have more than 1e-7 in common on every axis.
    pub(super) fn overlaps(&self, bounds: Bounds) -> bool {
        self.boxes.iter().any(|shape| {
            (0..3).all(|axis| {
                let (from, to) = self.side(shape, axis);
                from.max(bounds.min[axis]) < to.min(bounds.max[axis]) - EPSILON
            })
        })
    }

    /// What remains of `distance` on `axis` for `bounds`.
    pub(super) fn stop(&self, bounds: Bounds, axis: usize, distance: f64) -> f64 {
        let forward = distance > 0.0;
        let front = if forward {
            bounds.max[axis]
        } else {
            bounds.min[axis]
        };
        // The first plane ahead of the face, within 1e-7.
        let mut planes = self.planes[axis].iter().map(|&p| self.world(axis, p));
        let plane = if forward {
            planes.find(|&p| p > front - EPSILON)
        } else {
            planes.take_while(|&p| p <= front + EPSILON).last()
        };
        let Some(plane) = plane else {
            return distance;
        };
        let mut nearest = None;
        for shape in self.boxes {
            let across = [(axis + 1) % 3, (axis + 2) % 3].into_iter().all(|other| {
                let (from, to) = self.side(shape, other);
                from <= bounds.max[other] - EPSILON && to > bounds.min[other] + EPSILON
            });
            if !across {
                continue;
            }
            let (from, to) = self.side(shape, axis);
            // Where this box starts being full, beyond this plane.
            let (full, ahead) = if forward {
                let full = from.max(plane);
                (full, full < to)
            } else {
                let full = to.min(plane);
                (full, full > from)
            };
            if ahead {
                let gap = full - front;
                nearest = Some(nearest.map_or(
                    gap,
                    |n: f64| {
                        if forward { n.min(gap) } else { n.max(gap) }
                    },
                ));
            }
        }
        match nearest {
            Some(gap) if forward && gap >= -EPSILON => distance.min(gap),
            Some(gap) if !forward && gap <= EPSILON => distance.max(gap),
            _ => distance,
        }
    }
}
