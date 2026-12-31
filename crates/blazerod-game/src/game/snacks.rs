//! What is eaten or picked off a block by hand: cake and its candle, sweet berries, glow berries.

use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_protocol::BlockPos;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click, asks_the_block, clicks_the_block};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot};
use crate::loot::Context;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

impl Game {
    /// False if the click does nothing to such a block, and goes on.
    pub(super) fn use_snack(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        if playing.player.game_mode == GameType::Spectator {
            return false;
        }
        match state.block().interaction() {
            "CakeBlock" => self.add_candle(id, click, state) || self.eat_cake(id, click, state),
            "CandleCakeBlock" => self.eat_cake(id, click, state),
            "SweetBerryBushBlock" | "CaveVinesBlock" | "CaveVinesPlantBlock" => {
                self.pick_berries(id, click, state)
            }
            _ => false,
        }
    }

    /// `CakeBlock.useItemOn`: a candle of either hand goes on a whole cake.
    fn add_candle(&mut self, id: i32, click: Click, state: BlockState) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        if state.get(properties::BITES) != Some(0) || !asks_the_block(playing, click) {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let mut inventory = playing.player.inventory();
        let Slot::Stack(stack) = &inventory.slots[slot] else {
            return false;
        };
        let item = stack.kind.item;
        // Only the candles have a block of their name with a cake under it.
        let Some(cake) = Block::from_name(&format!("{}_cake", item.name())) else {
            return false;
        };
        if !playing.player.abilities.instabuild && inventory.take_one(slot) {
            *playing.player.inventory_mut() = inventory;
            playing.body.equipment.touch();
        }
        let pos = [click.pos.x, click.pos.y, click.pos.z];
        self.snack_sound(pos, SoundEvent::BLOCK_CAKE_ADD_CANDLE, 1.0);
        self.chunks
            .change_block(pos, cake.default_state(), UPDATE_ALL);
        self.swing_arm(id, click.offhand);
        true
    }

    /// `CakeBlock.eat`: a slice for who is hungry. A cake with a candle gives it back.
    fn eat_cake(&mut self, id: i32, click: Click, state: BlockState) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let candle = state.block() != Block::CAKE;
        if candle {
            let selected = usize::from(playing.player.selected_slot);
            let held = match &playing.player.inventory().slots[selected] {
                Slot::Stack(stack) => Some(stack.kind.item),
                _ => None,
            };
            // What lights it, and an empty hand on a lit candle, are answered elsewhere.
            let lit = state.get(properties::LIT) == Some(true);
            if held.is_some_and(super::ignite::lights)
                || (held.is_none() && lit && click.cursor[1] > 0.5)
            {
                return false;
            }
        }
        let player = &playing.player;
        if !clicks_the_block(playing, click) || !(player.abilities.invulnerable || player.food < 20)
        {
            return false;
        }
        playing.player.eat(2, 0.4);
        let bites = if candle {
            0
        } else {
            state.get(properties::BITES).unwrap_or(0)
        };
        // Past the sixth bite there is no such state: the cake is gone.
        let next = Block::CAKE
            .default_state()
            .set(properties::BITES, bites + 1)
            .unwrap_or(Block::AIR.default_state());
        let pos = [click.pos.x, click.pos.y, click.pos.z];
        self.chunks.change_block(pos, next, UPDATE_ALL);
        if candle {
            self.drop_destroyed(&[(pos, state)]);
        }
        self.swing_arm(id, false);
        true
    }

    /// `useWithoutItem` of a sweet berry bush and `CaveVines.use`.
    fn pick_berries(&mut self, id: i32, click: Click, state: BlockState) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        if !clicks_the_block(playing, click) {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let bone_meal = matches!(&playing.player.inventory().slots[selected],
            Slot::Stack(stack) if stack.kind.item == Item::BONE_MEAL);
        let (table, sound, picked) = if state.block() == Block::SWEET_BERRY_BUSH {
            let age = state.get(properties::AGE).unwrap_or(0);
            // Bone meal grows a bush which is not ripe.
            if age <= 1 || (age < 3 && bone_meal) {
                return false;
            }
            (
                "minecraft:harvest/sweet_berry_bush",
                SoundEvent::BLOCK_SWEET_BERRY_BUSH_PICK_BERRIES,
                state.set(properties::AGE, 1),
            )
        } else {
            if state.get(properties::BERRIES) != Some(true) {
                return false;
            }
            (
                "minecraft:harvest/cave_vine",
                SoundEvent::BLOCK_CAVE_VINES_PICK_BERRIES,
                state.set(properties::BERRIES, false),
            )
        };
        let context = Context {
            block_state: Some(state),
            ..Context::default()
        };
        // Drawn all the same under the game rule `block_drops`, and given to nobody
        // (`popResource`).
        let picked_off = self.roll_entity_loot(table, None, &context);
        if self.block_drops() {
            for stack in picked_off {
                self.pop_resource(click.pos, stack);
            }
        }
        let pitch = 0.8 + self.loot.level.next_float() * 0.4;
        let pos = [click.pos.x, click.pos.y, click.pos.z];
        self.snack_sound(pos, sound, pitch);
        if let Some(picked) = picked {
            self.chunks.change_block(pos, picked, UPDATE_CLIENTS);
        }
        self.swing_arm(id, false);
        true
    }

    /// A sound of the blocks which everybody around hears.
    fn snack_sound(&mut self, pos: [i32; 3], sound: SoundEvent, pitch: f32) {
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 1.0, pitch);
    }
}

#[cfg(test)]
mod tests;
