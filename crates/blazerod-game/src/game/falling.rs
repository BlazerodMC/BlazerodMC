//! The blocks which fall: from the cell they leave to the one they are set down in
//! (`FallingBlockEntity`).

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::damage::{Placed, Through};
use super::window::anvil::{is_anvil, worn};
use crate::block;
use crate::body::cell;
use crate::collision::{BlockView, Bounds};
use crate::falling::{FallingBlock, is_free};
use crate::loaded_chunks::Fallen;
use crate::world_change::UPDATE_ALL;

/// `DATA_START_POS`, the first of the entity's own.
const DATA_START_POS: u8 = 8;
/// What a block which has nowhere to stay keeps of its speed as it lands.
const LANDING: [f64; 3] = [0.7, -0.5, 0.7];
/// `LevelEvent` of an anvil which is set down, and of one which breaks.
const ANVIL_LANDS: i32 = 1031;
/// The level event of a block which breaks into its pieces.
const BLOCK_BROKEN: i32 = 2001;
const BLOCK_BROKEN_MUTE: i32 = 2014;
const ANVIL_BREAKS: i32 = 1029;

/// What the clients are told of it besides its spawn packet.
pub(super) fn data(block: &FallingBlock) -> Vec<(u8, EntityValue<'static>)> {
    // The origin, where one which did not fall here has it, is what clients suppose.
    let [x, y, z] = block.start;
    let told = (block.start != [0; 3]).then(|| {
        let start = EntityValue::BlockPos(BlockPos { x, y, z });
        (DATA_START_POS, start)
    });
    told.into_iter().collect()
}

/// Whether a block falling into `current` takes its place (`canBeReplaced` with empty hands,
/// from above).
fn gives_way(current: BlockState) -> bool {
    match current.block() {
        // Only the thinnest snow.
        Block::SNOW => current.get(properties::LAYERS) == Some(1),
        _ => current.replaceable(),
    }
}

/// The `LevelEvent` of one which breaks where it lands (`onBrokenAfterFall`).
fn broken_sound(block: Block) -> Option<i32> {
    match block {
        Block::POINTED_DRIPSTONE => Some(1045),
        Block::SULFUR_SPIKE => Some(1052),
        Block::ICICLE => Some(1055),
        _ => is_anvil(block).then_some(ANVIL_BREAKS),
    }
}

impl Game {
    /// The entities of the blocks which have left their cells.
    pub(super) fn spawn_fallen(&mut self) {
        for fallen in std::mem::take(&mut self.chunks.fallen) {
            self.spawn_falling(fallen);
        }
    }

    /// The entity of one (`FallingBlockEntity.fall`).
    fn spawn_falling(&mut self, fallen: Fallen) {
        let Fallen { pos, state, hurts } = fallen;
        let [x, y, z] = pos.map(f64::from);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let at = [x + 0.5, y, z + 0.5];
        // Its water stays behind.
        let state = state.set(properties::WATERLOGGED, false).unwrap_or(state);
        let mut block = FallingBlock::new(self.last_entity_id, uuid, at, state);
        // `AnvilBlock.falling`.
        block.hurts = if state.block().class() == "AnvilBlock" {
            Some((2.0, 40))
        } else {
            hurts
        };
        // Suspicious sand and gravel never stand again (`disableDrop`).
        block.cancel_drop = state.block().shape_update() == "BrushableBlock";
        self.add_entity(block);
    }

    /// What becomes of the falling block at `at`, which stands on something or has been too
    /// long in the air.
    pub(super) fn settle_falling(&mut self, at: usize) {
        let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) else {
            return;
        };
        let (position, on_ground) = (block.position, block.on_ground);
        let in_water = block.in_water;
        let landed = on_ground || in_water.is_some();
        let fallen = std::mem::take(&mut block.fall_distance);
        let (drops, silent) = (block.drop_item, block.silent());
        if landed {
            block.velocity = [0, 1, 2].map(|a| block.velocity[a] * LANDING[a]);
        }
        // What it was before it landed is what it drops.
        let fell = block.state.block();
        // What it lands on is hurt before it is set down, and may wear an anvil.
        if on_ground && fallen > 0.0 {
            self.crush(at, fallen);
        }
        let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) else {
            return;
        };
        let (state, cancelled) = (block.state, block.cancel_drop);
        let anvil = state.block().class() == "AnvilBlock" && !silent;
        let sound = broken_sound(state.block()).filter(|_| !silent);
        let pos = in_water.unwrap_or_else(|| cell(position));
        let [x, y, z] = pos;
        let current = self.chunks.block_state(x, y, z);
        if landed && current.is_some_and(|current| current.block() == Block::MOVING_PISTON) {
            // It waits for the block which moves to arrive.
            if let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) {
                block.slow_down();
            }
            return;
        }
        if landed && cancelled {
            if let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) {
                block.removed = true;
            }
            if let Some(sound) = sound {
                self.level_event(sound, pos, 0);
            }
            if state.block().shape_update() == "BrushableBlock" {
                // Its pieces fly from its middle, without a sound if it is silent.
                let event = if silent {
                    BLOCK_BROKEN_MUTE
                } else {
                    BLOCK_BROKEN
                };
                let [x, y, z] = position;
                let middle = cell([x, y + 0.49, z]);
                self.level_event(event, middle, i32::from(state.id()));
            }
            return;
        }
        let below = self.chunks.block_state(x, y - 1, z);
        let held = below.is_some_and(|below| !is_free(below));
        // A stalactite has nothing to hang from on a floor.
        let holds = |heights| block::can_survive(&self.chunks, heights, pos, state);
        let survives = self.chunks.heights(pos).is_none_or(holds);
        // Water which holds concrete powder back is as good as a floor.
        let held = on_ground && held || in_water.is_some();
        let stays = held && current.is_some_and(gives_way) && survives;
        let stays = stays && crate::block::holds_where_it_lands(&self.chunks, pos, state);
        // `FallingBlockEntity.tick`: a block which takes water and lands in a source has it.
        let state = match current.is_some_and(block::is_water_source) {
            true => state.set(properties::WATERLOGGED, true).unwrap_or(state),
            false => state,
        };
        if let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) {
            block.removed = true;
        }
        if stays && self.chunks.change_block(pos, state, UPDATE_ALL) {
            if let Some((replaced, heights)) = current.zip(self.chunks.heights(pos))
                && let Some(hard) =
                    block::solidified(&self.chunks, heights, pos, replaced, state.block())
            {
                self.chunks
                    .change_block(pos, hard.default_state(), UPDATE_ALL);
            }
            if anvil {
                self.level_event(ANVIL_LANDS, pos, 0);
            }
            return;
        }
        if drops && self.game_rules.values.entity_drops {
            // Not one which is given up in the air.
            if let Some(sound) = sound.filter(|_| landed) {
                self.level_event(sound, pos, 0);
            }
            self.drop_block_item(position, fell);
        }
    }

    /// `FallingBlockEntity.causeFallDamage` of the falling block at `at`, which lands after
    /// `fallen` blocks.
    fn crush(&mut self, at: usize, fallen: f64) {
        let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) else {
            return;
        };
        let Some((each, most)) = block.hurts else {
            return;
        };
        let steps = (fallen - 1.0).ceil() as i32;
        if steps < 0 {
            return;
        }
        let damage = ((steps as f32 * each).floor() as i32).min(most) as f32;
        let (id, state, bounds) = (block.id, block.state, block.bounds());
        let position = block.position;
        self.hurt_under(id, state.block(), damage, &bounds, position);
        if is_anvil(state.block())
            && damage > 0.0
            && self.entities.random.next_float() < 0.05 + steps as f32 * 0.05
            && let Some(block) = self.entities.store.at_mut::<FallingBlock>(at)
        {
            match worn(state) {
                Some(worn) => block.state = worn,
                None => block.cancel_drop = true,
            }
        }
    }

    /// Hurts the living in `bounds` with what the block of the entity `id` does.
    fn hurt_under(
        &mut self,
        id: i32,
        block: Block,
        damage: f32,
        bounds: &Bounds,
        position: [f64; 3],
    ) {
        let kind = if is_anvil(block) {
            "minecraft:falling_anvil"
        } else if block.survival() == "SpeleothemBlock" {
            "minecraft:falling_stalactite"
        } else {
            "minecraft:falling_block"
        };
        let (Some(kind), Some(name)) = (DAMAGE_TYPE.registry.id(kind), self.entity_name(id)) else {
            return;
        };
        let met = |other: Bounds| {
            (0..3).all(|a| other.min[a] < bounds.max[a] && other.max[a] > bounds.min[a])
        };
        let mobs = self.mobs().iter();
        let mobs: Vec<(i32, [f64; 3])> = mobs
            .filter(|mob| !mob.dead() && met(mob.bounds()))
            .map(|mob| (mob.id, mob.position))
            .collect();
        // The knockback takes the way to the one hurt from what the direct entity flies: it
        // is thrown away from where the block is.
        let away = |to: [f64; 3]| [0, 1, 2].map(|a| to[a] - position[a]);
        for (mob, at) in mobs {
            let direct = Some((id, away(at)));
            let placed = Placed {
                no_projectile: true,
                ..Placed::default()
            };
            self.hurt_mob_from(mob, kind, damage, None, direct, &placed);
        }
        let mut players: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, one)| {
                !matches!(
                    one.player.game_mode,
                    GameType::Creative | GameType::Spectator
                ) && met(one.bounds())
            })
            .map(|(&id, _)| id)
            .collect();
        players.sort_unstable();
        for player in players {
            let at = self.players.get(&player).map(|one| one.player.position);
            let through = Through {
                id,
                position,
                velocity: at.map_or([0.0; 3], away),
                name: name.clone(),
                knocks: false,
                pierces: false,
            };
            let placed = Placed {
                no_projectile: true,
                ..Placed::default()
            };
            self.damaged_from(player, kind, damage, None, Some(through), placed);
        }
    }

    /// `spawnAtLocation` of the item of `block`.
    fn drop_block_item(&mut self, position: [f64; 3], block: Block) {
        let Some(item) = Item::from_name(block.name()) else {
            return;
        };
        let mut item = self.new_item(position, crate::crafting::stack(item, 1, None));
        item.pickup_delay = 10;
        self.add_item(item);
    }
}

#[cfg(test)]
mod tests;
