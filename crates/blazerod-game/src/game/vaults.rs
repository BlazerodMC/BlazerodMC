//! The trial vault: it wakes for a player close by who has not had its reward, takes a key from
//! them, and throws out what was drawn for them one stack at a time.

use blazerod_data::properties::{self, VaultState};
use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::drops::TABLES;
use super::place::{BLOCKS_SOURCE, Click};
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::loot::Context;
use crate::player::index_of;
use crate::vault::{self, Config, Data};
use crate::world_change::UPDATE_ALL;

/// Level events of its waking, its falling asleep and of a stack coming out.
const ACTIVATED: i32 = 3015;
const DEACTIVATED: i32 = 3016;
const EJECTED: i32 = 3017;
/// The ticks between two looks for players, and between two stacks.
const PAUSE: i64 = 20;
/// The ticks between a key and the opening.
const UNLOCKING: i64 = 14;
/// The ticks in which a second refusal makes no sound.
const REFUSAL: i64 = 15;
/// The ticks between two items shown.
const SHOWN: i64 = 20;
/// How high over its bottom the stacks come out: 1.2, less what a throw upwards drops.
const MOUTH: f64 = 1.2 - 0.125;
/// Three times narrower than a dispenser throws.
const SPREAD: f64 = 0.017_227_5 * 2.0;

fn phase(state: BlockState) -> VaultState {
    let phase = state.get(properties::VAULT_STATE);
    phase.unwrap_or(VaultState::Inactive)
}

impl Game {
    pub(super) fn tick_workers(&mut self) {
        let all: Vec<[i32; 3]> = self.chunks.workers().collect();
        for pos @ [x, y, z] in all {
            let chunk = ChunkPos {
                x: x >> 4,
                z: z >> 4,
            };
            let levels = self.tickets.levels(chunk);
            if levels.loading > BLOCK_TICKING_LEVEL || levels.simulation > BLOCK_TICKING_LEVEL {
                continue;
            }
            match self.chunks.block_state(x, y, z) {
                Some(state) if state.block() == Block::VAULT => self.tick_vault(pos, state),
                // Not before its entities are there: it counts its own.
                Some(state) if state.block() == Block::TRIAL_SPAWNER => {
                    if !self.entities_awaited(chunk) {
                        self.tick_trial(pos, state);
                    }
                }
                Some(state) if state.block() == Block::JUKEBOX => self.tick_jukebox(pos),
                Some(_) => self.chunks.forget_worker(pos),
                None => {}
            }
        }
    }

    fn tick_vault(&mut self, pos: [i32; 3], state: BlockState) {
        let Some(entry) = self.chunks.worker_entry(pos) else {
            return;
        };
        let now = self.time;
        let was = phase(state);
        let shows = was == VaultState::Active && now % SHOWN == 0;
        let changes = now >= vault::resumes_at(entry);
        if !shows && !changes {
            return;
        }
        let (config, mut data) = (Config::read(entry), Data::read(entry));
        let before = (data.shown.clone(), data.connected.clone());
        if shows {
            data.shown = self.shown_item(pos, &config, was);
        }
        let next = if changes {
            self.next_phase(pos, was, &config, &mut data)
        } else {
            was
        };
        if next != was {
            self.change_phase(pos, state, next, &config, &mut data);
        }
        let shown = before != (data.shown.clone(), data.connected.clone());
        self.chunks
            .write_worker(pos, shown, |entry| data.write(entry));
    }

    fn next_phase(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        phase: VaultState,
        config: &Config,
        data: &mut Data,
    ) -> VaultState {
        let range = match phase {
            VaultState::Inactive => config.activation,
            VaultState::Active => config.deactivation,
            VaultState::Unlocking => {
                data.resumes_at = self.time + PAUSE;
                return VaultState::Ejecting;
            }
            VaultState::Ejecting => {
                let progress = data.progress();
                if let Some(stack) = data.eject.pop() {
                    self.eject_reward(pos, stack, progress);
                    data.shown = data.eject.last().cloned();
                    data.resumes_at = self.time + PAUSE;
                    return VaultState::Ejecting;
                }
                data.ejections = 0;
                config.deactivation
            }
        };
        self.connect([x, y, z], data, range);
        data.resumes_at = self.time + PAUSE;
        match data.connected.is_empty() {
            true => VaultState::Inactive,
            false => VaultState::Active,
        }
    }

    /// Finds the players within `range` who have not been rewarded.
    fn connect(&mut self, pos: [i32; 3], data: &mut Data, range: f64) {
        let near = self.players.values().filter_map(|playing| {
            let at = playing.player.position.map(f64::floor);
            let far = (0..3).map(|a| (at[a] - f64::from(pos[a])).powi(2));
            let near = far.sum::<f64>() < range * range;
            let looks = playing.player.game_mode == GameType::Spectator;
            let seen = near && !looks && !playing.death.buried;
            (seen && !data.has_rewarded(playing.uuid)).then_some(playing.uuid)
        });
        let mut found: Vec<u128> = near.collect();
        found.sort_unstable();
        data.connected = found;
    }

    /// The block takes `next`, with what is heard and seen of it.
    fn change_phase(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
        next: VaultState,
        config: &Config,
        data: &mut Data,
    ) {
        let Some(new) = state.set(properties::VAULT_STATE, next) else {
            return;
        };
        self.chunks.change_block(pos, new, UPDATE_ALL);
        let ominous = i32::from(state.get(properties::OMINOUS) == Some(true));
        if phase(state) == VaultState::Ejecting {
            self.vault_sound(pos, SoundEvent::BLOCK_VAULT_CLOSE_SHUTTER, 1.0);
        }
        match next {
            VaultState::Inactive => {
                data.shown = None;
                self.level_event(DEACTIVATED, pos, ominous);
            }
            VaultState::Active => {
                if data.shown.is_none() {
                    data.shown = self.shown_item(pos, config, next);
                }
                self.level_event(ACTIVATED, pos, ominous);
            }
            VaultState::Unlocking => {
                self.vault_sound(pos, SoundEvent::BLOCK_VAULT_INSERT_ITEM, 1.0);
            }
            VaultState::Ejecting => {
                self.vault_sound(pos, SoundEvent::BLOCK_VAULT_OPEN_SHUTTER, 1.0);
            }
        }
    }

    fn vault_sound(&mut self, [x, y, z]: [i32; 3], sound: SoundEvent, pitch: f32) {
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 1.0, pitch);
    }

    /// One of what a key would give now, for the glass of the vault.
    fn shown_item(&mut self, pos: [i32; 3], config: &Config, phase: VaultState) -> Option<Stack> {
        if config.key.is_none() || phase == VaultState::Inactive {
            return None;
        }
        let name = config.display.as_ref().unwrap_or(&config.table);
        let mut drawn = self.reward(pos, name, None, true);
        if drawn.is_empty() {
            return None;
        }
        let at = self.loot.level.next_int_bounded(drawn.len() as i32);
        Some(drawn.swap_remove(at as usize))
    }

    /// Draws the table `name` for `player`, holding the key. What is only shown is drawn from
    /// the random of the level, not from the sequence of the table.
    fn reward(
        &mut self,
        [x, y, z]: [i32; 3],
        name: &str,
        player: Option<i32>,
        shown: bool,
    ) -> Vec<Stack> {
        let Ok(table) = TABLES.get(name) else {
            return Vec::new();
        };
        let luck = player
            .and_then(|id| self.players.get(&id))
            .map_or(0.0, |playing| {
                playing.player.value(const { index_of("minecraft:luck") }) as f32
            });
        let context = Context {
            block_state: None,
            tool: None,
            through_projectile: false,
            explosion_radius: None,
            luck,
            this_entity: player.is_some(),
            on_fire: false,
            wool: None,
            chicken: None,
            killed_by_player: false,
            baby: false,
            by_skeleton: false,
            unfound_map: false,
            above: self.chunks.block_state(x, y + 1, z),
            below: self.chunks.block_state(x, y - 1, z),
        };
        let random = match table.sequence() {
            Some(sequence) if !shown => {
                self.loot.sequences.get(sequence, self.loot.world_seed) as &mut _
            }
            _ => &mut self.loot.level as &mut dyn RandomSource,
        };
        let drops = table.roll(&context, random);
        let stacks = drops.into_iter().map(|drop| {
            let components = drop.components().map(blazerod_nbt::Tag::Compound);
            crate::crafting::stack(drop.item, drop.count, components.as_ref())
        });
        stacks.collect()
    }

    fn eject_reward(&mut self, pos @ [x, y, z]: [i32; 3], stack: Stack, progress: f32) {
        let at = [f64::from(x) + 0.5, f64::from(y) + MOUTH, f64::from(z) + 0.5];
        self.toss(at, [0.0, 1.0, 0.0], SPREAD, stack);
        self.level_event(EJECTED, pos, 0);
        let pitch = 0.8 + 0.4 * progress;
        self.vault_sound(pos, SoundEvent::BLOCK_VAULT_EJECT_ITEM, pitch);
    }

    /// A key, or anything else, held out to a vault which is awake. False leaves the click to
    /// what follows.
    pub(super) fn use_vault(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let mode = playing.player.game_mode;
        if state.block() != Block::VAULT || mode == GameType::Spectator {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let Slot::Stack(held) = &playing.player.inventory().slots[slot] else {
            return false;
        };
        if playing.body.data.flag(SHIFT) || phase(state) != VaultState::Active {
            return false;
        }
        let held = held.clone();
        let (uuid, kept) = (playing.uuid, playing.player.abilities.instabuild);
        self.swing_arm_of_all(id, click.offhand);
        let Some(entry) = self.chunks.worker_entry(pos) else {
            return true;
        };
        let (config, mut data) = (Config::read(entry), Data::read(entry));
        let Some(key) = &config.key else {
            return true;
        };
        if held.kind != key.kind || held.count < key.count {
            self.refuse(pos, SoundEvent::BLOCK_VAULT_INSERT_ITEM_FAIL);
            return true;
        }
        if data.has_rewarded(uuid) {
            self.refuse(pos, SoundEvent::BLOCK_VAULT_REJECT_REWARDED_PLAYER);
            return true;
        }
        let mut drawn = self.reward(pos, &config.table, Some(id), false);
        if drawn.is_empty() {
            return true;
        }
        if !kept && let Some(playing) = self.players.get_mut(&id) {
            for _ in 0..key.count {
                playing.player.inventory_mut().take_one(slot);
            }
        }
        data.ejections = drawn.len() as i32;
        data.shown = drawn.last().cloned();
        data.eject.append(&mut drawn);
        data.resumes_at = self.time + UNLOCKING;
        self.change_phase(pos, state, VaultState::Unlocking, &config, &mut data);
        data.reward(uuid);
        self.connect(pos, &mut data, config.deactivation);
        self.chunks
            .write_worker(pos, true, |entry| data.write(entry));
        true
    }

    fn refuse(&mut self, pos: [i32; 3], sound: SoundEvent) {
        let now = self.time;
        let Some(last) = self.chunks.worker_time(pos) else {
            return;
        };
        if now >= *last + REFUSAL {
            *last = now;
            self.vault_sound(pos, sound, 1.0);
        }
    }
}

#[cfg(test)]
mod tests;
