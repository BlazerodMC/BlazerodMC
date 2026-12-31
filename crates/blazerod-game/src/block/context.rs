//! What the rules ask of the placement: the world around, the rotation, the clicked point.

use std::ops::{Deref, RangeInclusive};

use blazerod_data::{Aabb, Block, BlockState, Fluid, properties, synced};

use super::{Direction, Refusal, Use, multiface, redstone};
use crate::collision::{BlockView, EPSILON, offset};
use blazerod_worldgen::mth::{cos, sin};

/// `SupportType`, the kind of face asked for.
pub(super) const FULL: u32 = 0;
pub(super) const CENTER: u32 = 1;
pub(super) const RIGID: u32 = 2;

/// The blocks around a position, as the rules read them.
pub(super) struct World<'a, V> {
    pub view: &'a V,
    /// The build heights of the world.
    pub heights: RangeInclusive<i32>,
}

/// A placement: the world around, and what the player did.
pub(super) struct Context<'a, V> {
    pub(super) world: World<'a, V>,
    pub used: &'a Use<'a>,
    /// Where the block goes.
    pub pos: [i32; 3],
    /// It takes the place of the clicked block (`replacingClickedOnBlock`).
    pub replacing: bool,
}

impl Direction {
    pub(crate) const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    pub(super) fn step(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    pub(crate) fn from(self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        let [dx, dy, dz] = self.step();
        [
            x.saturating_add(dx),
            y.saturating_add(dy),
            z.saturating_add(dz),
        ]
    }

    pub(crate) fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    /// A quarter turn seen from above; up and down do not turn.
    pub(super) fn counter_clockwise(self) -> Self {
        self.clockwise().opposite()
    }

    pub(super) fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            vertical => vertical,
        }
    }

    pub(super) fn axis(self) -> properties::Axis {
        match self {
            Self::Down | Self::Up => properties::Axis::Y,
            Self::North | Self::South => properties::Axis::Z,
            Self::West | Self::East => properties::Axis::X,
        }
    }

    pub(crate) fn of(facing: properties::Facing) -> Self {
        use properties::Facing;
        match facing {
            Facing::Down => Self::Down,
            Facing::Up => Self::Up,
            Facing::North => Self::North,
            Facing::South => Self::South,
            Facing::West => Self::West,
            Facing::East => Self::East,
        }
    }

    pub(super) fn facing(self) -> properties::Facing {
        use properties::Facing;
        match self {
            Self::Down => Facing::Down,
            Self::Up => Facing::Up,
            Self::North => Facing::North,
            Self::South => Facing::South,
            Self::West => Facing::West,
            Self::East => Facing::East,
        }
    }
}

/// `Direction.fromYRot`: where a player turned to `yaw` looks, level.
pub(super) fn horizontal(yaw: f32) -> Direction {
    let quarter = (f64::from(yaw) / 90.0 + 0.5).floor() as i32;
    [
        Direction::South,
        Direction::West,
        Direction::North,
        Direction::East,
    ][(quarter & 3) as usize]
}

impl<'a, V> Deref for Context<'a, V> {
    type Target = World<'a, V>;

    fn deref(&self) -> &Self::Target {
        &self.world
    }
}

impl<V: BlockView> World<'_, V> {
    pub(super) fn state(&self, [x, y, z]: [i32; 3]) -> Result<BlockState, Refusal> {
        if !self.heights.contains(&y) {
            return Ok(Block::VOID_AIR.default_state());
        }
        self.view.block_state(x, y, z).ok_or(Refusal::Denied)
    }

    /// A water source, or a block holding one.
    pub(super) fn water(&self, pos: [i32; 3]) -> Result<bool, Refusal> {
        let state = self.state(pos)?;
        // Only a source has eight levels without falling.
        let full = state.fluid_amount() == 8 && !state.fluid_falling();
        Ok(state.fluid() == Fluid::WATER && full)
    }

    /// `isFaceSturdy` of the face `face` of the block at `pos`: `support` is the ordinal of
    /// `SupportType`.
    pub(super) fn sturdy(
        &self,
        state: BlockState,
        pos: [i32; 3],
        face: Direction,
        support: u32,
    ) -> bool {
        // Bamboo and dripstone are offset by position: their centre is judged in place, the
        // table only holding at (0, 0, 0).
        let vertical = matches!(face, Direction::Down | Direction::Up);
        if support == CENTER && vertical && state.collision_offset() {
            let middle = (0.4375, 0.5625);
            return covers(
                &face_of(state.collision_shape(), state, pos, face),
                middle,
                middle,
            );
        }
        self.view.sturdy_faces(pos, state) & (1 << (face as u32 * 3 + support)) != 0
    }

    /// `hasNeighborSignal`. A source whose signal is not known here refuses the placement.
    pub(super) fn powered(&self, pos: [i32; 3]) -> Result<bool, Refusal> {
        for towards in Direction::ALL {
            // A neighbour in a chunk which is not loaded refuses too.
            self.state(towards.from(pos))?;
        }
        if redstone::unknown_reaches(self.view, pos) {
            return Err(Refusal::Unsupported);
        }
        Ok(redstone::has_neighbor_signal(self.view, pos))
    }
}

impl<'a, V: BlockView> Context<'a, V> {
    /// Picks the cell: the clicked block if it can be replaced, otherwise the one in front of
    /// its face.
    pub(super) fn new(view: &'a V, used: &'a Use<'a>) -> Result<Self, Refusal> {
        let mut context = Self {
            world: World {
                view,
                heights: used.heights.clone(),
            },
            used,
            pos: used.clicked,
            replacing: true,
        };
        if !context.replaceable(used.clicked)? {
            context.replacing = false;
            context.pos = used.face.from(used.clicked);
            if !context.replaceable(context.pos)? {
                return Err(Refusal::Denied);
            }
        }
        Ok(context)
    }

    /// The height of the clicked point above the bottom of the cell `pos`.
    pub(super) fn click_height(&self, pos: [i32; 3]) -> f64 {
        let clicked = f64::from(self.used.clicked[1]) + f64::from(self.used.cursor[1]);
        clicked - f64::from(pos[1])
    }

    /// The top of the cell is aimed at: by the face, or by the point clicked on a side.
    pub(super) fn upper_half(&self) -> bool {
        match self.used.face {
            Direction::Down => true,
            Direction::Up => false,
            _ => self.click_height(self.pos) > 0.5,
        }
    }

    /// `canBeReplaced` of the block at `pos` against this placement.
    pub(super) fn replaceable(&self, pos: [i32; 3]) -> Result<bool, Refusal> {
        let state = self.state(pos)?;
        let block = state.block();
        let own = self.used.item == block.item();
        // `super.canBeReplaced` of what stacks: replaced by anything else.
        let default = || Ok(state.replaceable() && !own);
        let more = |count: Option<u8>| own && !self.used.sneaking && count.is_some_and(|c| c < 4);
        // The other families that stack onto themselves are not implemented: only their answer
        // to other items is.
        let unstacked = |replaced: bool| {
            if own {
                Err(Refusal::Unsupported)
            } else {
                Ok(replaced)
            }
        };
        match block.replacement() {
            "BlockBehaviour" => Ok(state.replaceable() && !own),
            "SlabBlock" => Ok(own && self.completes_slab(state, pos)),
            "CandleBlock" if more(state.get(properties::CANDLES)) => Ok(true),
            "TurtleEggBlock" if more(state.get(properties::EGGS)) => Ok(true),
            "CandleBlock" | "TurtleEggBlock" => default(),
            "SeaPickleBlock" if more(state.get(properties::PICKLES)) => Ok(true),
            "FlowerBedBlock" if more(state.get(properties::FLOWER_AMOUNT)) => Ok(true),
            "LeafLitterBlock" if more(state.get(properties::SEGMENT_AMOUNT)) => Ok(true),
            "SeaPickleBlock" | "FlowerBedBlock" | "LeafLitterBlock" => default(),
            // More snow goes on from the top, or from beside the cell.
            "SnowLayerBlock" => Ok(match state.get(properties::LAYERS) {
                Some(layers) if own && layers < 8 => {
                    !self.replacing || self.used.face == Direction::Up
                }
                layers => layers == Some(1),
            }),
            "MultifaceBlock" => Ok(!own || multiface::vacant(state)?),
            "ScaffoldingBlock" => unstacked(false),
            "PitcherCropBlock" => Ok(false),
            // Vanilla also keeps the head's item out, which only matters for a replaceable body.
            "GrowingPlantBodyBlock" if !state.replaceable() => Ok(false),
            // A vine looks at the aimed cell, even when asked about another one.
            "VineBlock" => {
                let aimed = self.state(self.pos)?;
                if aimed.block() != block {
                    return Ok(state.replaceable() && !own);
                }
                let faces = [
                    properties::UP,
                    properties::NORTH,
                    properties::EAST,
                    properties::SOUTH,
                    properties::WEST,
                ];
                Ok(faces.iter().any(|&face| aimed.get(face) == Some(false)))
            }
            _ => Err(Refusal::Unsupported),
        }
    }

    /// The second half of a slab goes onto the first.
    fn completes_slab(&self, state: BlockState, pos: [i32; 3]) -> bool {
        use properties::Type;
        let Some(kind @ (Type::Top | Type::Bottom)) = state.get(properties::TYPE) else {
            return false;
        };
        if !self.replacing {
            return true;
        }
        let above = self.click_height(pos) > 0.5;
        let side = !matches!(self.used.face, Direction::Down | Direction::Up);
        if kind == Type::Bottom {
            self.used.face == Direction::Up || above && side
        } else {
            self.used.face == Direction::Down || !above && side
        }
    }

    /// `Direction.fromYRot` of the rotation.
    pub(super) fn horizontal(&self) -> Direction {
        horizontal(self.used.yaw)
    }

    /// `Direction.orderedByNearest`: the six directions, from the closest to the look to the
    /// farthest.
    pub(super) fn looking(&self) -> [Direction; 6] {
        looking(self.used.yaw, self.used.pitch)
    }

    /// `getNearestLookingDirections`: for a neighbouring cell, the clicked support comes first.
    pub(super) fn directions(&self) -> [Direction; 6] {
        let mut directions = self.looking();
        if !self.replacing {
            let behind = self.used.face.opposite();
            if let Some(at) = directions.iter().position(|&d| d == behind) {
                directions[..=at].rotate_right(1);
            }
        }
        directions
    }

    /// An entity covers the collision shape of `state` placed at `pos`.
    pub(super) fn obstructed(&self, state: BlockState) -> bool {
        state.collision_shape().iter().any(|shape| {
            self.used.entities.iter().any(|entity| {
                (0..3).all(|axis| {
                    let corner = f64::from(self.pos[axis]);
                    let from = (shape[axis] + corner).max(entity.min[axis]);
                    let to = (shape[axis + 3] + corner).min(entity.max[axis]);
                    from < to - EPSILON
                })
            })
        })
    }
}

/// The `[x0, x1, z0, z1]` rectangles that `boxes` occupies on its top or bottom face.
pub(super) fn face_of(
    boxes: &[Aabb],
    state: BlockState,
    [x, _, z]: [i32; 3],
    face: Direction,
) -> Vec<[f64; 4]> {
    let [dx, _, dz] = offset(state, x, z);
    boxes
        .iter()
        .filter(|b| match face {
            Direction::Up => b[1] < 1.0 - EPSILON && b[4] >= 1.0 - EPSILON,
            _ => b[1] <= EPSILON && b[4] > EPSILON,
        })
        .map(|b| [b[0] + dx, b[3] + dx, b[2] + dz, b[5] + dz])
        .collect()
}

/// The union of `rects` covers the rectangle `x` × `z`.
pub(crate) fn covers(rects: &[[f64; 4]], x: (f64, f64), z: (f64, f64)) -> bool {
    // Between two consecutive edges everything is full or everything is empty: the middle is
    // enough.
    let cuts = |from: f64, to: f64, low: usize| {
        let mut cuts: Vec<f64> = rects.iter().flat_map(|r| [r[low], r[low + 1]]).collect();
        cuts.retain(|&c| c > from && c < to);
        cuts.extend([from, to]);
        cuts.sort_by(f64::total_cmp);
        let wide = cuts.windows(2).filter(|w| w[1] - w[0] > EPSILON);
        wide.map(|w| (w[0] + w[1]) / 2.0).collect::<Vec<_>>()
    };
    let deep = cuts(z.0, z.1, 2);
    cuts(x.0, x.1, 0).iter().all(|&x| {
        deep.iter().all(|&z| {
            let holds = |r: &[f64; 4]| r[0] < x && x < r[1] && r[2] < z && z < r[3];
            rects.iter().any(holds)
        })
    })
}

/// The fluid has the tag `name`.
pub(super) fn has_fluid_tag(fluid: Fluid, name: &str) -> bool {
    synced::TAGS
        .iter()
        .filter(|registry| registry.registry == Fluid::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(tag, ids)| *tag == name && ids.contains(&fluid.id()))
}

/// `Level.isWaterAt`: the fluid of the state is water.
pub(crate) fn is_water_at(state: BlockState) -> bool {
    has_fluid_tag(state.fluid(), "minecraft:water")
}

/// `isSourceOfType(Fluids.WATER)`: flowing water has the same fluid here, with fewer than eight
/// levels or falling.
pub(crate) fn is_water_source(state: BlockState) -> bool {
    state.fluid() == Fluid::WATER && state.fluid_amount() == 8 && !state.fluid_falling()
}

/// `SnowyBlock.isSnowySetting`: what makes the block under it snowy.
pub(super) fn is_snow(above: BlockState) -> bool {
    has_tag(above.block(), "minecraft:snow")
}

/// The block has the tag `name`.
pub(crate) fn has_tag(block: Block, name: &str) -> bool {
    synced::TAGS
        .iter()
        .filter(|registry| registry.registry == Block::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(tag, ids)| *tag == name && ids.contains(&block.id()))
}

/// The six directions by how near they are to a look of this `yaw` and `pitch`, in degrees.
pub(super) fn looking(yaw_degrees: f32, pitch_degrees: f32) -> [Direction; 6] {
    const RADIANS: f32 = std::f32::consts::PI / 180.0;
    let pitch = pitch_degrees * RADIANS;
    let yaw = -yaw_degrees * RADIANS;
    let (pitch_sin, pitch_cos) = (sin(pitch), cos(pitch));
    let (yaw_sin, yaw_cos) = (sin(yaw), cos(yaw));
    // For each axis, the side looked towards and how large the look is along it: the two
    // level ones before the tilt, which `pitch_cos` then shares out.
    let east = if yaw_sin > 0.0 {
        Direction::East
    } else {
        Direction::West
    };
    let south = if yaw_cos > 0.0 {
        Direction::South
    } else {
        Direction::North
    };
    let upright = if pitch_sin < 0.0 {
        Direction::Up
    } else {
        Direction::Down
    };
    let [east_west, north_south] = [(east, yaw_sin.abs()), (south, yaw_cos.abs())];
    // A tie between the level axes goes to north and south.
    let [(major, major_size), (minor, minor_size)] = if east_west.1 > north_south.1 {
        [east_west, north_south]
    } else {
        [north_south, east_west]
    };
    // Up or down goes before both level axes, after both, or else between them.
    let tilt = pitch_sin.abs();
    let [first, second, third] = if tilt > major_size * pitch_cos {
        [upright, major, minor]
    } else if minor_size * pitch_cos > tilt {
        [major, minor, upright]
    } else {
        [major, upright, minor]
    };
    // The other three are the same, turned around.
    [
        first,
        second,
        third,
        third.opposite(),
        second.opposite(),
        first.opposite(),
    ]
}
