//! What connects to its neighbours: fences, panes, bars, walls and fence gates.

use blazerod_data::{Block, BlockState, Property, properties};

use super::context::{Context, FULL, World, covers, face_of, has_tag};
use super::family::with;
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// The sides, with the property of a fence and that of a wall.
const SIDES: [(Direction, Property<bool>, Property<properties::Side>); 4] = [
    (Direction::North, properties::NORTH, properties::NORTH_SIDE),
    (Direction::East, properties::EAST, properties::EAST_SIDE),
    (Direction::South, properties::SOUTH, properties::SOUTH_SIDE),
    (Direction::West, properties::WEST, properties::WEST_SIDE),
];

/// `FenceGateBlock.connectsToDirection`: a fence gate connects by its two ends.
fn gate(state: BlockState, side: Direction) -> bool {
    let across = side.clockwise().axis();
    let facing = state.get(properties::FACING).map(Direction::of);
    state.block().placement() == "FenceGateBlock" && facing.is_some_and(|d| d.axis() == across)
}

fn bars(state: BlockState) -> bool {
    state.block().placement() == "IronBarsBlock"
}

/// `Block.isExceptionForConnection`: full, but nothing hooks onto them.
fn shunned(block: Block) -> bool {
    let shunned = [
        Block::BARRIER,
        Block::CARVED_PUMPKIN,
        Block::JACK_O_LANTERN,
        Block::MELON,
        Block::PUMPKIN,
    ];
    // Vanilla lists leaves too: they never offer a sturdy face, so there is nothing to exclude.
    shunned.contains(&block) || has_tag(block, "minecraft:shulker_boxes")
}

/// The face of `next`, towards `side` of the block at `pos`, that something can hook onto.
fn solid<V: BlockView>(world: &World<V>, pos: [i32; 3], side: Direction, next: BlockState) -> bool {
    let at = side.from(pos);
    !shunned(next.block()) && world.sturdy(next, at, side.opposite(), FULL)
}

/// Whether `block`, a fence, a pane, a bar or a wall, connects to `next` on its side `side`.
pub(super) fn joins<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    side: Direction,
    next: BlockState,
) -> bool {
    let other = next.block();
    let solid = solid(world, pos, side, next);
    match block.placement() {
        "FenceBlock" => {
            let wooden = |block| has_tag(block, "minecraft:wooden_fences");
            let same = has_tag(other, "minecraft:fences") && wooden(other) == wooden(block);
            solid || same || gate(next, side)
        }
        "IronBarsBlock" => solid || bars(next) || has_tag(other, "minecraft:walls"),
        _ => has_tag(other, "minecraft:walls") || solid || bars(next) || gate(next, side),
    }
}

/// The property of a fence or a pane for its side `side`.
pub(super) fn arm(side: Direction) -> Option<Property<bool>> {
    SIDES.into_iter().find(|s| s.0 == side).map(|s| s.1)
}

/// The sides `block` connects on at the chosen position.
fn sides<V: BlockView>(context: &Context<V>, block: Block) -> Result<[bool; 4], Refusal> {
    let mut joined = [false; 4];
    for (joined, (side, ..)) in joined.iter_mut().zip(SIDES) {
        let next = context.state(side.from(context.pos))?;
        *joined = joins(context, context.pos, block, side, next);
    }
    Ok(joined)
}

/// A fence or a pane.
pub(super) fn post<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let mut state = block.default_state();
    for ((_, arm, _), joined) in SIDES.into_iter().zip(sides(context, block)?) {
        state = with(state, arm, joined)?;
    }
    Ok(state)
}

pub(super) fn wall<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let joined = sides(context, block)?;
    let above = context.state(Direction::Up.from(context.pos))?;
    let state = raise(context.pos, block.default_state(), joined, above)?;
    let water = context.water(context.pos)?;
    with(state, properties::WATERLOGGED, water)
}

/// `WallBlock.updateShape`: the side towards the changed neighbour is judged again, the others are
/// kept, and all of them against the block above.
pub(super) fn wall_update<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    let mut joined = [false; 4];
    for (joined, (side, _, arm)) in joined.iter_mut().zip(SIDES) {
        *joined = if side == towards {
            joins(world, pos, state.block(), side, next)
        } else {
            state.get(arm) != Some(properties::Side::None)
        };
    }
    let above = if towards == Direction::Up {
        next
    } else {
        world.state(Direction::Up.from(pos))?
    };
    raise(pos, state, joined, above)
}

/// A wall reaches the top (`tall`) where the block above covers it, and keeps its post unless
/// it runs straight.
fn raise(
    pos: [i32; 3],
    mut state: BlockState,
    joined: [bool; 4],
    top: BlockState,
) -> Result<BlockState, Refusal> {
    use properties::Side;
    let above = Direction::Up.from(pos);
    // Some blocks cover with their outline rather than their collision.
    let outline = has_tag(top.block(), "minecraft:wall_side_shape_override");
    let shape = if outline {
        top.outline_shape()
    } else {
        top.collision_shape()
    };
    let under = face_of(shape, top, above, Direction::Down);
    let mut tall = [false; 4];
    for (i, (side, _, arm)) in SIDES.into_iter().enumerate() {
        // From the post to the edge, two sixteenths wide.
        let [x, _, z] = side.step();
        let span = |step| match step {
            -1 => (0.0, 0.5625),
            1 => (0.4375, 1.0),
            _ => (0.4375, 0.5625),
        };
        let shape = if !joined[i] {
            Side::None
        } else if covers(&under, span(x), span(z)) {
            tall[i] = true;
            Side::Tall
        } else {
            Side::Low
        };
        state = with(state, arm, shape)?;
    }
    let [north, east, south, west] = joined;
    let stacked = top.block().placement() == "WallBlock" && top.get(properties::UP) == Some(true);
    let corner = north != south || east != west || joined == [false; 4];
    let straight = tall[0] && tall[2] || tall[1] && tall[3];
    let post = (0.4375, 0.5625);
    let up = stacked
        || corner
        || !straight
            && (has_tag(top.block(), "minecraft:wall_post_override") || covers(&under, post, post));
    with(state, properties::UP, up)
}

pub(super) fn fence_gate<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let powered = context.powered(context.pos)?;
    let looking = context.horizontal();
    let mut walled = false;
    for side in [looking.clockwise(), looking.clockwise().opposite()] {
        let next = context.state(side.from(context.pos))?;
        walled |= has_tag(next.block(), "minecraft:walls");
    }
    let state = with(block.default_state(), properties::FACING, looking.facing())?;
    let state = with(state, properties::OPEN, powered)?;
    let state = with(state, properties::POWERED, powered)?;
    with(state, properties::IN_WALL, walled)
}
