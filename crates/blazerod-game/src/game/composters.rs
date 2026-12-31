//! Composters (`ComposterBlock`): what may be composted fills one a layer at a time, a full one
//! ripens into bone meal, and hoppers and droppers feed it from above and empty it from below.

use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click, asks_the_block, clicks_the_block};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The level at which a composter takes no more, and soon ripens.
const FULL: u8 = 7;
/// The level of a ripe one, which gives its bone meal.
const RIPE: u8 = 8;
/// The level event of something thrown in: its data says whether a layer came of it.
const FILLED_EVENT: i32 = 1500;
/// How wide around its middle the bone meal comes out, and how high.
const SPREAD: f32 = 0.7;
const HEIGHT: f64 = 1.01;
const PICKUP_DELAY: i32 = 10;

/// What a composter makes of an item (`minecraft:compostable`).
#[derive(Debug, PartialEq)]
enum Layers {
    Fixed(i32),
    /// A layer this many times in a hundred, and always into an empty composter.
    Chance(i32),
}

fn layers(stack: &Stack) -> Option<Layers> {
    let set = match stack.patch("compostable") {
        // The item's own, unless the stack has taken it off.
        None => return provided(stack.kind.item.defaults().compostable?),
        Some(set) => set?,
    };
    let Tag::Compound(compostable) = set else {
        return None;
    };
    match compostable.get("layers")? {
        Tag::Int(layers) => Some(Layers::Fixed(*layers)),
        Tag::String(provider) => provided(&provider.to_string_lossy()),
        _ => None,
    }
}

/// The number providers of vanilla's data pack (`context_int_provider/compostable/`).
fn provided(name: &str) -> Option<Layers> {
    match name.strip_prefix("minecraft:compostable/")? {
        "low" => Some(Layers::Chance(30)),
        "low_medium" => Some(Layers::Chance(50)),
        "medium" => Some(Layers::Chance(65)),
        "medium_high" => Some(Layers::Chance(85)),
        "always_add_one" => Some(Layers::Fixed(1)),
        _ => None,
    }
}

/// How full the composter `state` is, none if it is not one.
fn level(state: BlockState) -> Option<u8> {
    let composter = state.block() == Block::COMPOSTER;
    state.get(properties::LEVEL).filter(|_| composter)
}

fn filled_to(state: BlockState, level: u8) -> BlockState {
    let new = state.set(properties::LEVEL, level);
    new.unwrap_or(state)
}

impl Game {
    /// `addLayer`: one item of `stack` goes into the composter at `pos`, which may rise. False
    /// if there is no composter with room there, or the item is not compostable.
    pub(super) fn compost(&mut self, pos @ [x, y, z]: [i32; 3], stack: &Stack) -> bool {
        let state = self.chunks.block_state(x, y, z);
        let Some((state, level)) = state.and_then(|state| Some((state, level(state)?))) else {
            return false;
        };
        let Some(layers) = layers(stack).filter(|_| level < FULL) else {
            return false;
        };
        let more = match layers {
            Layers::Fixed(layers) => layers,
            Layers::Chance(_) if level == 0 => 1,
            Layers::Chance(chance) => i32::from(self.loot.level.next_int_bounded(100) < chance),
        };
        if more > 0 {
            let up = i32::from(level).saturating_add(more).min(i32::from(FULL));
            let new = filled_to(state, up as u8);
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
        self.level_event(FILLED_EVENT, pos, i32::from(more > 0));
        true
    }

    /// `extractProduce`: the bone meal of a ripe composter comes out on top of it.
    fn take_produce(&mut self, pos: [i32; 3], state: BlockState) {
        let random = &mut self.loot.level;
        let mut spread = || f64::from((random.next_float() - 0.5) * SPREAD);
        let [x, y, z] = pos.map(f64::from);
        let position = [x + 0.5 + spread(), y + HEIGHT, z + 0.5 + spread()];
        let mut item = self.new_item(position, Stack::plain(Item::BONE_MEAL, 1));
        item.pickup_delay = PICKUP_DELAY;
        self.add_item(item);
        self.chunks
            .change_block(pos, filled_to(state, 0), UPDATE_ALL);
        let sound = i32::from(SoundEvent::BLOCK_COMPOSTER_EMPTY.id());
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
    }

    /// Whether the clicked block is a composter which takes the click: an item it composts, or
    /// the main hand on a ripe one.
    pub(super) fn use_composter(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let spectator = playing.player.game_mode == GameType::Spectator;
        let Some(level) = level(state).filter(|_| !spectator) else {
            return false;
        };
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let kept = playing.player.abilities.instabuild;
        // Sneaking with something in a hand leaves the block alone.
        if !asks_the_block(playing, click) {
            return false;
        }
        let inventory = playing.player.inventory();
        let stack = match &inventory.slots[slot] {
            Slot::Stack(stack) if level < RIPE && layers(stack).is_some() => Some(stack.clone()),
            _ => None,
        };
        if let Some(stack) = stack {
            // A full one takes the click and nothing else.
            if self.compost(pos, &stack)
                && !kept
                && let Some(playing) = self.players.get_mut(&id)
            {
                playing.player.inventory_mut().take_one(slot);
                playing.send_slots(&[slot]);
            }
        } else if level == RIPE && !click.offhand && clicks_the_block(playing, click) {
            self.take_produce(pos, state);
        } else {
            return false;
        }
        self.swing_arm(id, click.offhand);
        true
    }

    /// A hopper or a dropper gives the composter at `pos`, through its face `face`, one item of
    /// `stack`. Only the top one takes anything.
    pub(super) fn compost_through(
        &mut self,
        pos: [i32; 3],
        face: Direction,
        stack: &Stack,
    ) -> bool {
        face == Direction::Up && self.compost(pos, stack)
    }
}

#[cfg(test)]
mod tests;
