//! `ContainerOpenersCounter`: how many players look into each barrel and chest, and what that
//! shows and sounds like to those around.

use blazerod_data::{Block, REGISTRIES, properties};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Open;
use crate::block::{Direction, connected};
use crate::collision::BlockView;
use crate::container;
use crate::game::place::BLOCKS_SOURCE;
use crate::game::{Game, Playing};
use crate::world_change::UPDATE_ALL;

/// `CHECK_TICK_DELAY`: how long after an opening the players are counted again.
const RECHECK: i32 = 5;

/// The id of a sound in the registry.
pub(super) fn sound(name: &str) -> Option<i32> {
    let sounds = REGISTRIES
        .iter()
        .find(|registry| registry.name == "minecraft:sound_event")?;
    sounds.id(name).map(i32::from)
}

/// `ChestBlock.getOpenChestSound` and `getCloseChestSound`, those of the barrel for it.
pub(super) fn lid_sound(block: Block, open: bool) -> Option<i32> {
    let material = match block.class() {
        "BarrelBlock" => "barrel",
        "EnderChestBlock" => "ender_chest",
        "ShulkerBoxBlock" => "shulker_box",
        "CopperChestBlock" | "WeatheringCopperChestBlock" => {
            if block.name().contains("oxidized") {
                "copper_chest_oxidized"
            } else if block.name().contains("weathered") {
                "copper_chest_weathered"
            } else {
                "copper_chest"
            }
        }
        _ => "chest",
    };
    let action = if open { "open" } else { "close" };
    sound(&format!("minecraft:block.{material}.{action}"))
}

impl Open {
    fn containers(self) -> impl Iterator<Item = [i32; 3]> {
        let at = match self {
            Self::Ender(pos) => [Some(pos), None],
            // A furnace, a brewing stand and a hopper have no lid, count nobody and are silent.
            Self::Container { block, .. } if container::has_tick(block) => [None, None],
            Self::Trading(_)
            | Self::Table(_)
            | Self::Stonecutter(_)
            | Self::Smithing(_)
            | Self::Loom(_)
            | Self::Grindstone(_)
            | Self::Anvil(_)
            | Self::Enchanting(_)
            | Self::Cartography(_)
            | Self::Lectern(_)
            | Self::Beacon(_)
            | Self::Vehicle(_) => [None, None],
            Self::Container { first, second, .. } => [Some(first), second],
        };
        at.into_iter().flatten().map(|pos| [pos.x, pos.y, pos.z])
    }
}

fn spectator(playing: &Playing) -> bool {
    playing.player.game_mode == GameType::Spectator
}

impl Game {
    /// `startOpen` of the containers of the window `open` of `id`.
    pub(super) fn start_open(&mut self, id: i32, open: Open) {
        if self.players.get(&id).is_none_or(spectator) {
            return;
        }
        for pos in open.containers() {
            let Some(openers) = self.chunks.openers(pos) else {
                continue;
            };
            *openers += 1;
            let count = *openers;
            if count == 1 {
                self.show_lid(pos, true);
                self.schedule_recheck(pos);
            }
            self.openers_changed(pos, count);
        }
    }

    /// `stopOpen` of the windows which `id` has closed since the last call.
    pub(in crate::game) fn settle_openers(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let closed = std::mem::take(&mut playing.window.closed);
        if !spectator(playing) {
            for open in closed {
                self.stop_open(open);
            }
        }
    }

    /// The same for the open window of a player who is no longer in the game. Those they closed
    /// before have been told as they closed.
    pub(in crate::game) fn leave_containers(&mut self, playing: &mut Playing) {
        let window = std::mem::take(&mut playing.window);
        if !spectator(playing)
            && let Some(open) = window.open
        {
            self.stop_open(open);
        }
    }

    pub(super) fn stop_open(&mut self, open: Open) {
        for pos in open.containers() {
            // No count: another block has taken the place of the one opened.
            let Some(openers) = self.chunks.openers(pos).filter(|count| **count > 0) else {
                continue;
            };
            *openers -= 1;
            let count = *openers;
            if count == 0 {
                self.show_lid(pos, false);
            }
            self.openers_changed(pos, count);
        }
    }

    /// `recheckOpeners`, on the scheduled tick of the container at `pos`: counts those who look
    /// into it, whatever became of the others.
    pub(in crate::game) fn recheck_openers(&mut self, pos: [i32; 3]) {
        let looking = self.players.values().filter(|playing| {
            let open = playing.window.open;
            !spectator(playing) && open.is_some_and(|open| open.containers().any(|at| at == pos))
        });
        let count = looking.count() as i32;
        let Some(openers) = self.chunks.openers(pos) else {
            return;
        };
        let previous = std::mem::replace(openers, count);
        if previous != count {
            if previous == 0 {
                self.show_lid(pos, true);
            } else if count == 0 {
                self.show_lid(pos, false);
            }
        }
        self.openers_changed(pos, count);
        if count > 0 {
            self.schedule_recheck(pos);
        }
    }

    fn schedule_recheck(&mut self, [x, y, z]: [i32; 3]) {
        // A shulker box has no tick of its own to count them again.
        if let Some(state) = self.chunks.block_state(x, y, z)
            && state.block().class() != "ShulkerBoxBlock"
        {
            self.chunks
                .schedule_tick([x, y, z], state.block(), RECHECK, 0);
        }
    }

    /// `openerCountChanged`: the clients move the lid of a chest themselves.
    fn openers_changed(&mut self, [x, y, z]: [i32; 3], count: i32) {
        if let Some(state) = self.chunks.block_state(x, y, z)
            && state.block().class() != "BarrelBlock"
        {
            // Written as a byte.
            self.block_event([x, y, z], state.block(), 1, count as u8);
        }
    }

    /// `onOpen` and `onClose`: the sound, and the `open` state of a barrel.
    fn show_lid(&mut self, pos: [i32; 3], open: bool) {
        let [x, y, z] = pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let mut at = pos.map(|c| f64::from(c) + 0.5);
        let barrel = state.block().class() == "BarrelBlock";
        // Half the way towards where the sound of the block comes from.
        let towards = if barrel {
            state.get(properties::FACING).map(Direction::of)
        } else {
            match connected(state) {
                // Heard once for a double chest, from between its halves.
                Some((properties::Type::Left, _)) => return,
                Some((properties::Type::Right, towards)) => Some(towards),
                _ => None,
            }
        };
        if let Some(towards) = towards {
            for (at, step) in at.iter_mut().zip(towards.from([0; 3])) {
                *at += f64::from(step) / 2.0;
            }
        }
        if let Some(sound) = lid_sound(state.block(), open) {
            let pitch = self.entities.random.next_float() * 0.1 + 0.9;
            self.play_sound(None, at, sound, BLOCKS_SOURCE, 0.5, pitch);
        }
        if barrel && let Some(new) = state.set(properties::OPEN, open) {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
    }
}
