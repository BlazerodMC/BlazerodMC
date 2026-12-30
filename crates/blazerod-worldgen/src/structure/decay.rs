//! What a ruined portal does to each block of its template before writing it: its
//! processors (`RuleProcessor`, `BlockAgeProcessor`, `ProtectedBlockProcessor`,
//! `LavaSubmergedBlockProcessor` and `BlackstoneReplaceProcessor`), in that order.

use blazerod_data::{Block, BlockState};

use super::template::{Mirror, Rotation};
use crate::{
    feature::{self, Level},
    random::{LegacyRandom, RandomSource, position_seed},
    region::Region,
};

/// How a portal has aged (`RuinedPortalPiece.Properties`, and where it lies).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decay {
    /// The part of the replaced blocks which become mossy.
    pub mossiness: f32,
    /// No magma, and lava turned to netherrack.
    pub cold: bool,
    /// On the floor of the sea, where lava is magma.
    pub sunk: bool,
    pub blackstone: bool,
}

/// What becomes of each block in the blackstone portals.
const BLACKSTONE: [(&str, &str); 23] = [
    ("cobblestone", "blackstone"),
    ("mossy_cobblestone", "blackstone"),
    ("stone", "polished_blackstone"),
    ("stone_bricks", "polished_blackstone_bricks"),
    ("mossy_stone_bricks", "polished_blackstone_bricks"),
    ("cobblestone_stairs", "blackstone_stairs"),
    ("mossy_cobblestone_stairs", "blackstone_stairs"),
    ("stone_stairs", "polished_blackstone_stairs"),
    ("stone_brick_stairs", "polished_blackstone_brick_stairs"),
    (
        "mossy_stone_brick_stairs",
        "polished_blackstone_brick_stairs",
    ),
    ("cobblestone_slab", "blackstone_slab"),
    ("mossy_cobblestone_slab", "blackstone_slab"),
    ("smooth_stone_slab", "polished_blackstone_slab"),
    ("stone_slab", "polished_blackstone_slab"),
    ("stone_brick_slab", "polished_blackstone_brick_slab"),
    ("mossy_stone_brick_slab", "polished_blackstone_brick_slab"),
    ("stone_brick_wall", "polished_blackstone_brick_wall"),
    ("mossy_stone_brick_wall", "polished_blackstone_brick_wall"),
    ("cobblestone_wall", "blackstone_wall"),
    ("mossy_cobblestone_wall", "blackstone_wall"),
    ("chiseled_stone_bricks", "chiseled_polished_blackstone"),
    ("cracked_stone_bricks", "cracked_polished_blackstone_bricks"),
    ("iron_bars", "iron_chain"),
];

/// `Direction.Plane.HORIZONTAL`.
const HORIZONTAL: [&str; 4] = ["north", "east", "south", "west"];

/// Whether `state` is in a tag of blocks, which vanilla's data cannot lack.
pub(crate) fn tagged(state: BlockState, tag: &str) -> bool {
    let blocks = feature::tag("minecraft:block", tag).unwrap_or_default();
    blocks.contains(&state.block().id())
}

impl Decay {
    /// What is written at `pos` for the `state` of a template turned as said, `None` for
    /// nothing.
    pub(super) fn apply(
        self,
        region: &Region,
        pos: [i32; 3],
        state: BlockState,
        turn: (Mirror, Rotation),
    ) -> Option<BlockState> {
        let [x, y, z] = pos;
        let random = || LegacyRandom::new(position_seed(x, y, z));
        let state = self.rules(state, &mut random());
        let state = self.aged(state, turn, &mut random());
        let there = region.block(pos);
        if tagged(there, "minecraft:features_cannot_replace") {
            return None;
        }
        let full = (0..6).all(|face| feature::face_is_full(state.collision_shape(), face));
        let state = if there.block() == Block::LAVA && !full {
            Block::LAVA.default_state()
        } else {
            state
        };
        Some(if self.blackstone {
            blackened(state)
        } else {
            state
        })
    }

    /// The first rule which matches: gold taken away, lava cooled, netherrack heated. A
    /// chance is drawn only for the block it is about.
    fn rules(self, state: BlockState, random: &mut LegacyRandom) -> BlockState {
        let block = state.block();
        if block == Block::GOLD_BLOCK && random.next_float() < 0.3 {
            return Block::AIR.default_state();
        }
        if block == Block::LAVA {
            if self.sunk {
                return Block::MAGMA_BLOCK.default_state();
            }
            if self.cold {
                return Block::NETHERRACK.default_state();
            }
            if random.next_float() < 0.2 {
                return Block::MAGMA_BLOCK.default_state();
            }
        }
        if !self.cold && block == Block::NETHERRACK && random.next_float() < 0.07 {
            return Block::MAGMA_BLOCK.default_state();
        }
        state
    }

    /// Stone cracked, mossed and worn down, obsidian made to cry.
    fn aged(
        self,
        state: BlockState,
        turn: (Mirror, Rotation),
        random: &mut LegacyRandom,
    ) -> BlockState {
        let block = state.block();
        if block == Block::STONE_BRICKS
            || block == Block::STONE
            || block == Block::CHISELED_STONE_BRICKS
        {
            if random.next_float() >= 0.5 {
                return state;
            }
            let plain = [
                Block::CRACKED_STONE_BRICKS.default_state(),
                stairs(Block::STONE_BRICK_STAIRS, turn, random),
            ];
            let mossy = [
                Block::MOSSY_STONE_BRICKS.default_state(),
                stairs(Block::MOSSY_STONE_BRICK_STAIRS, turn, random),
            ];
            return self.one_of(plain, mossy, random);
        }
        if tagged(state, "minecraft:stairs") {
            if random.next_float() >= 0.5 {
                return state;
            }
            let plain = [
                Block::STONE_SLAB.default_state(),
                Block::STONE_BRICK_SLAB.default_state(),
            ];
            let mossy = [
                like(Block::MOSSY_STONE_BRICK_STAIRS, state),
                Block::MOSSY_STONE_BRICK_SLAB.default_state(),
            ];
            return self.one_of(plain, mossy, random);
        }
        let slab = tagged(state, "minecraft:slabs");
        if slab || tagged(state, "minecraft:walls") {
            let mossy = if slab {
                Block::MOSSY_STONE_BRICK_SLAB
            } else {
                Block::MOSSY_STONE_BRICK_WALL
            };
            return if random.next_float() < self.mossiness {
                like(mossy, state)
            } else {
                state
            };
        }
        if block == Block::OBSIDIAN && random.next_float() < 0.15 {
            return Block::CRYING_OBSIDIAN.default_state();
        }
        state
    }

    fn one_of(
        self,
        plain: [BlockState; 2],
        mossy: [BlockState; 2],
        random: &mut LegacyRandom,
    ) -> BlockState {
        let of = if random.next_float() < self.mossiness {
            mossy
        } else {
            plain
        };
        of[random.next_int_bounded(2) as usize]
    }
}

/// `block` with every property of `state` it has too (`withPropertiesOf`).
fn like(block: Block, state: BlockState) -> BlockState {
    let with = |new: BlockState, (name, value)| new.with_property(name, value).unwrap_or(new);
    state.properties().fold(block.default_state(), with)
}

/// Stairs facing and standing as drawn, within the template: then turned as it is.
fn stairs(block: Block, turn: (Mirror, Rotation), random: &mut LegacyRandom) -> BlockState {
    let mut facing = random.next_int_bounded(4) as usize;
    let half = ["top", "bottom"][random.next_int_bounded(2) as usize];
    let mirrored = match turn.0 {
        Mirror::None => false,
        Mirror::FrontBack => facing % 2 == 1,
        Mirror::LeftRight => facing % 2 == 0,
    };
    if mirrored {
        facing += 2;
    }
    let facing = HORIZONTAL[(facing + turn.1 as usize) % 4];
    let state = block.default_state();
    let state = state.with_property("facing", facing).unwrap_or(state);
    state.with_property("half", half).unwrap_or(state)
}

/// The blackstone of a block, which keeps only its facing, its half and its slab type.
fn blackened(state: BlockState) -> BlockState {
    let name = state.block().name();
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let found = BLACKSTONE.iter().find(|known| known.0 == name);
    let Some(new) = found.and_then(|known| Block::from_name(&format!("minecraft:{}", known.1)))
    else {
        return state;
    };
    let kept = state
        .properties()
        .filter(|(name, _)| matches!(*name, "facing" | "half" | "type"));
    kept.fold(new.default_state(), |new, (name, value)| {
        new.with_property(name, value).unwrap_or(new)
    })
}
