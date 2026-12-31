//! The drops of a broken block: `Block.getDrops` and `spawnAfterBreak`.
//!
//! The stacks and the experience are only returned: the caller spawns them, and discards both
//! when the `block_drops` game rule is off (the draws are made anyway).
//!
//! The entities a broken block lets out are not made here: see [`LootTables::block_drops`].

use blazerod_data::{Block, BlockState, Item};
use blazerod_worldgen::random::RandomSource;

use super::{Context, Drop, LootTables, RandomSequences, Refusal, Tool};
use crate::tool;

/// What breaks the block, which decides the parameters of the roll.
#[derive(Debug, Clone, Copy)]
pub enum Cause<'a> {
    /// A player who mined it, outside creative mode. The tool is the main hand as it was before
    /// the block wore it out.
    Player(Tool<'a>),
    /// `onExplosionHit`. `radius` only when the explosion decays its drops
    /// (`DESTROY_WITH_DECAY`); `entity` when it has a direct source entity; `by_player` when a
    /// player is behind it, which gives experience; `creative` when that player is in creative or
    /// spectator mode (`preventsBlockDrops`), which only the creaking heart asks.
    Explosion {
        radius: Option<f32>,
        entity: bool,
        by_player: bool,
        creative: bool,
        /// The block is on its way, carried by a moving piston.
        carried: bool,
    },
    /// `Block.dropResources` with neither tool nor breaker: support removed, fluid...
    World,
}

/// A block that breaks. The neighbours are those of the world when vanilla rolls, which depends
/// on the case:
///
/// - a player mining a two block plant (`DoublePlantBlock`: tall grass, large fern, tall flowers,
///   pitcher crop...): the world before the break (`playerWillDestroy`);
/// - a player mining anything else: once the block is removed and the neighbours updated;
/// - an explosion, or [`Cause::World`]: before the block is removed.
#[derive(Debug, Clone, Copy)]
pub struct Broken<'a> {
    pub state: BlockState,
    pub cause: Cause<'a>,
    /// `hasCorrectToolForDrops` of the stack that mines, which may have a `tool` component of its
    /// own; see [`correct_for_drops`]. Only read for a player.
    pub correct_tool: bool,
    /// `None` for a chunk that is not loaded.
    pub above: Option<BlockState>,
    pub below: Option<BlockState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockDrops {
    pub stacks: Vec<Drop>,
    /// The value of the orbs to award.
    pub experience: i32,
}

/// `Player.hasCorrectToolForDrops` with `Tool.isCorrectForDrops`, on the `tool` component that
/// `item` has by default.
#[must_use]
pub fn correct_for_drops(state: BlockState, item: Item) -> bool {
    !state.requires_tool() || tool::of_item(item, state.block()).correct
}

impl LootTables {
    /// What breaking a block gives. The stacks come from the sequence of the table, the experience
    /// from `level_random`, the generator of the dimension.
    ///
    /// Two effects of breaking are entities and are left to the caller, once there are any to
    /// spawn: the silverfish of an infested block broken without silk touch
    /// (`InfestedBlock.spawnAfterBreak`: player, explosion and world), and the bees of a hive
    /// (`BeehiveBlock.playerDestroy`, `getDrops` for TNT or a creeper, `onExplosionHit`).
    ///
    /// # Errors
    ///
    /// A refusal is not "no drop": vanilla gives something, which the caller has to say it lost.
    /// The draws of the sequence may have been made, as vanilla would.
    pub fn block_drops(
        &self,
        broken: &Broken,
        sequences: &mut RandomSequences,
        world_seed: i64,
        level_random: &mut dyn RandomSource,
    ) -> Result<BlockDrops, Refusal> {
        let block = broken.state.block();
        // `CreakingHeartBlock.tryAwardExperience`, whatever the tool.
        let heart = |random: &mut dyn RandomSource| {
            let natural = broken
                .state
                .properties()
                .any(|property| property == ("natural", "true"));
            match block.class() == "CreakingHeartBlock" && natural {
                true => 20 + random.next_int_bounded(5),
                false => 0,
            }
        };
        let mut awarded = 0;
        let (tool, radius, entity, gives_experience) = match broken.cause {
            Cause::Player(tool) => {
                // `playerWillDestroy`, before anything is rolled.
                awarded = heart(level_random);
                if !broken.correct_tool {
                    return Ok(BlockDrops {
                        experience: awarded,
                        ..BlockDrops::default()
                    });
                }
                (tool, None, true, true)
            }
            Cause::Explosion {
                radius,
                entity,
                by_player,
                creative,
                carried,
            } => {
                if by_player && !creative {
                    awarded = heart(level_random);
                }
                // `TntBlock.dropFromExplosion`, which is not asked of one a piston carries.
                if block.class() == "TntBlock" && !carried {
                    return Ok(BlockDrops::default());
                }
                (empty_hand(), radius, entity, by_player)
            }
            Cause::World => (empty_hand(), None, false, true),
        };
        // `MovingPistonBlock.getDrops` rolls the block that its block entity carries.
        if block.class() == "MovingPistonBlock" {
            return Err(Refusal::BlockEntity);
        }
        let context = Context {
            block_state: Some(broken.state),
            tool: Some(tool),
            through_projectile: false,
            explosion_radius: radius,
            luck: 0.0,
            this_entity: entity,
            on_fire: false,
            wool: None,
            chicken: None,
            killed_by_player: false,
            by_skeleton: false,
            baby: false,
            unfound_map: false,
            above: broken.above,
            below: broken.below,
            open_water: false,
            biome: None,
        };
        // `onExplosionHit` calls `spawnAfterBreak` before the loot, the others after it.
        let explosion = matches!(broken.cause, Cause::Explosion { .. });
        if explosion && gives_experience {
            awarded += experience(block, &tool, level_random);
        }
        // `LiquidBlock.getDrops` is empty, and neither liquid has a table.
        let stacks = match block.loot_table() {
            None => Vec::new(),
            Some(name) => {
                let table = self
                    .get(name)
                    .map_err(|reason| Refusal::Table(reason.unwrap_or("unknown").to_owned()))?;
                match table.sequence() {
                    Some(sequence) => table.roll(&context, sequences.get(sequence, world_seed)),
                    None => table.roll(&context, level_random),
                }
            }
        };
        if !explosion && gives_experience {
            awarded += experience(block, &tool, level_random);
        }
        Ok(BlockDrops {
            stacks,
            experience: awarded,
        })
    }
}

fn empty_hand<'a>() -> Tool<'a> {
    Tool {
        item: Item::AIR,
        enchantments: &[],
    }
}

/// `spawnAfterBreak`: `tryDropExperience`, and `SpawnerBlock`, which ignores the tool.
fn experience(block: Block, tool: &Tool, random: &mut dyn RandomSource) -> i32 {
    if block.class() == "SpawnerBlock" {
        return 15 + random.next_int_bounded(15) + random.next_int_bounded(15);
    }
    let Some((min, max)) = block.experience() else {
        return 0;
    };
    let (min, max) = (i32::from(min), i32::from(max));
    let amount = match max > min {
        true => random.next_int_bounded(max - min + 1) + min,
        false => min,
    };
    // Silk touch is the only vanilla enchantment with a `block_experience` effect: it sets 0.
    match tool.level("minecraft:silk_touch") > 0 {
        true => 0,
        false => amount,
    }
}
