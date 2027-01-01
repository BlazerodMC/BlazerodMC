//! The features of the End: its small islands and the platform one arrives on.

use blazerod_data::Block;

use super::Level;
use crate::{random::RandomSource, region::Region};

/// The most one island looks at: eleven layers of fifteen by fifteen at most.
pub(super) const ISLAND_COST: u64 = 11 * 15 * 15;
/// The blocks of the platform.
pub(super) const PLATFORM_COST: u64 = 5 * 5 * 4;

/// `end_island` (`EndIslandFeature`): discs of end stone under one another, from a radius
/// of four to six down to nothing, each narrower by a half or one and a half.
pub(super) fn island(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
) -> bool {
    let stone = Block::END_STONE.default_state();
    let mut radius = (random.next_int_bounded(3) as f32) + 4.0;
    let mut y = origin[1];
    while radius > 0.5 {
        let (from, to) = ((-radius).floor() as i32, radius.ceil() as i32);
        let reach = (radius + 1.0) * (radius + 1.0);
        for x in from..=to {
            for z in from..=to {
                if (x * x + z * z) as f32 <= reach {
                    let at = [origin[0].wrapping_add(x), y, origin[2].wrapping_add(z)];
                    region.set_block(at, stone, 3);
                }
            }
        }
        radius -= random.next_int_bounded(2) as f32 + 0.5;
        y = y.wrapping_sub(1);
    }
    true
}

/// `end_platform` (`EndPlatformFeature`): five by five of obsidian under `origin`, and
/// three blocks of air over it.
pub(super) fn platform(region: &mut Region<'_>, origin: [i32; 3]) -> bool {
    for z in -2..=2 {
        for x in -2..=2 {
            for y in -1..3 {
                let block = if y == -1 { Block::OBSIDIAN } else { Block::AIR };
                let at = [
                    origin[0].wrapping_add(x),
                    origin[1].wrapping_add(y),
                    origin[2].wrapping_add(z),
                ];
                if region.block(at).block() != block {
                    region.set_block(at, block.default_state(), 3);
                }
            }
        }
    }
    true
}
