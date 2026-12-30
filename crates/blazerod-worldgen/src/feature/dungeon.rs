//! `monster_room`: a small room of cobblestone off a cave, with a spawner in the middle
//! and up to two chests against its walls.

use blazerod_data::{Block, BlockState};

use super::{Level, offset_by, predicate};
use crate::{
    random::RandomSource,
    region::{Loot, Region},
    structure::piece::reoriented,
};

const CHEST_LOOT: &str = "minecraft:chests/simple_dungeon";
/// What a spawner of a room may hold, one drawn evenly: zombies twice as often.
const MOBS: [&str; 4] = [
    "minecraft:skeleton",
    "minecraft:zombie",
    "minecraft:zombie",
    "minecraft:spider",
];
const SIDES: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
/// The rows of the floor and of the ceiling, from the origin.
const FLOOR: i32 = -1;
const CEILING: i32 = 4;
/// The most blocks a room looks at: 9 by 6 by 9 twice, their neighbours, and the chests.
pub(super) const COST: u64 = 2 * 9 * 6 * 9 * 3;

/// The room of one origin: how far its walls are from it.
#[derive(Clone, Copy)]
struct Room {
    origin: [i32; 3],
    /// Along `x` and `z`, the walls included.
    half: [i32; 2],
    cannot_replace: &'static [u16],
}

impl Room {
    fn wall(&self, [dx, _, dz]: [i32; 3]) -> bool {
        dx.abs() == self.half[0] || dz.abs() == self.half[1]
    }

    fn at(&self, offset: [i32; 3]) -> [i32; 3] {
        offset_by(self.origin, offset)
    }

    /// Writes unless the block there is one no feature replaces.
    fn set(&self, region: &mut Region<'_>, at: [i32; 3], state: BlockState) {
        if !predicate::in_block_tag(self.cannot_replace, region.block(at)) {
            region.set_block(at, state, 2);
        }
    }

    /// Whether the place is fit: solid above and below, and one to five doorways, two
    /// blocks high, in the walls.
    fn fits(&self, region: &Region<'_>) -> bool {
        let [x, z] = self.half;
        let mut doorways = 0;
        for dx in -x..=x {
            for dz in -z..=z {
                let solid = |dy| region.block(self.at([dx, dy, dz])).legacy_solid();
                if !solid(FLOOR) || !solid(CEILING) {
                    return false;
                }
                let open = |dy| region.block(self.at([dx, dy, dz])).air();
                doorways += u32::from(self.wall([dx, 0, dz]) && open(0) && open(1));
            }
        }
        (1..=5).contains(&doorways)
    }

    /// Hollows the inside and walls it, from under the ceiling down: the ceiling itself
    /// stays as it was found.
    fn build(&self, region: &mut Region<'_>, random: &mut impl RandomSource) {
        let [x, z] = self.half;
        let air = Block::CAVE_AIR.default_state();
        for dx in -x..=x {
            for dy in (FLOOR..CEILING).rev() {
                for dz in -z..=z {
                    let offset = [dx, dy, dz];
                    let at = self.at(offset);
                    let there = region.block(at);
                    let kept = there.block() == Block::CHEST;
                    if !(self.wall(offset) || dy == FLOOR) {
                        if !kept && there.block() != Block::SPAWNER {
                            self.set(region, at, air);
                        }
                        continue;
                    }
                    let below = region.block(offset_by(at, [0, -1, 0]));
                    if at[1] >= region.min_y() && !below.legacy_solid() {
                        // What would hang over a hole goes, whatever it is.
                        region.set_block(at, air, 2);
                    } else if there.legacy_solid() && !kept {
                        let mossy = dy == FLOOR && random.next_int_bounded(4) != 0;
                        let block = match mossy {
                            true => Block::MOSSY_COBBLESTONE,
                            false => Block::COBBLESTONE,
                        };
                        self.set(region, at, block.default_state());
                    }
                }
            }
        }
    }

    /// Tries three places for one chest: the first which is empty and touches one solid
    /// block takes it.
    fn chest(&self, region: &mut Region<'_>, random: &mut impl RandomSource) {
        let inside = self.half.map(|half| half - 1);
        for _ in 0..3 {
            let [dx, dz] = inside.map(|most| random.next_int_bounded(2 * most + 1) - most);
            let at = self.at([dx, 0, dz]);
            if !region.block(at).air() {
                continue;
            }
            let solid = |side| region.block(offset_by(at, side)).legacy_solid();
            if SIDES.into_iter().filter(|&side| solid(side)).count() != 1 {
                continue;
            }
            let chest = reoriented(region, at);
            self.set(region, at, chest);
            if region.block(at).block() == Block::CHEST {
                let loot = Loot {
                    table: CHEST_LOOT,
                    seed: random.next_long(),
                };
                region.set_loot(at, loot);
            }
            return;
        }
    }
}

/// Builds a room at `origin`, if the place is fit for one.
pub(super) fn place(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
    cannot_replace: &'static [u16],
) -> bool {
    // The walls are 3 or 4 blocks away, `x` drawn first.
    let x = random.next_int_bounded(2) + 3;
    let z = random.next_int_bounded(2) + 3;
    let room = Room {
        origin,
        half: [x, z],
        cannot_replace,
    };
    if !room.fits(region) {
        return false;
    }
    room.build(region, random);
    for _ in 0..2 {
        room.chest(region, random);
    }
    room.set(region, origin, Block::SPAWNER.default_state());
    if region.block(origin).block() == Block::SPAWNER {
        let mob = MOBS[random.next_int_bounded(MOBS.len() as i32) as usize];
        region.set_spawner(origin, mob);
    }
    true
}
