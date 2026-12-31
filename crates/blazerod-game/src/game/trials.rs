//! The trial spawner, so far: it shows what it is to make, and wakes for the players who come
//! within its range and in its sight.

use blazerod_data::properties::{self, TrialSpawnerState};
use blazerod_data::{Block, BlockState, EntityType};
use blazerod_nbt::Compound;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Game;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::raycast::clip_collider;
use crate::spawner::empty_data;
use crate::trial_spawner::{self, Data};
use crate::world_change::UPDATE_ALL;

/// Level events of players found, the data being how many are known.
const DETECTED: i32 = 3013;
/// The ticks between two looks for players.
const SCAN: i64 = 20;
/// The ticks a player newly found has before the next creature.
const GRACE: i64 = 40;

/// `BlockPos.asLong`.
fn packed([x, y, z]: [i32; 3]) -> i64 {
    let part = |value: i32, bits: u32| i64::from(value) & ((1 << bits) - 1);
    part(x, 26) << 38 | part(z, 26) << 12 | part(y, 12)
}

/// `WeightedList.getRandom`: no draw without a weight.
fn picked(random: &mut LegacyRandom, potentials: &[(i32, Compound)]) -> Option<Compound> {
    let weights = potentials.iter().map(|p| p.0);
    let total = weights.fold(0, i32::saturating_add);
    if total <= 0 {
        return None;
    }
    let mut drawn = random.next_int_bounded(total);
    let found = potentials.iter().find(|p| {
        drawn -= p.0;
        drawn < 0
    });
    found.map(|p| p.1.clone())
}

/// The world as it is looked through (`ClipContext.Block.VISUAL`): glass, bars and powder
/// snow hide nothing. Of the other blocks the collision shape does.
struct Sight<'a>(&'a LoadedChunks);

impl BlockView for Sight<'_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let state = self.0.block_state(x, y, z)?;
        let block = state.block();
        let name = block.name();
        let clear = block == Block::POWDER_SNOW
            || block.placement() == "WaterloggedTransparentBlock"
            || ["glass", "glass_pane", "_bars"]
                .iter()
                .any(|end| name.ends_with(end));
        Some(if clear {
            Block::AIR.default_state()
        } else {
            state
        })
    }
}

impl Game {
    pub(super) fn tick_trial(&mut self, pos: [i32; 3], state: BlockState) {
        let Some(entry) = self.chunks.worker_entry(pos) else {
            return;
        };
        let Some(was) = state.get(properties::TRIAL_SPAWNER_STATE) else {
            return;
        };
        let mut data = Data::read(entry);
        let before = (data.next.clone(), data.spawns_at, data.players.clone());
        let ominous = state.get(properties::OMINOUS) == Some(true);
        let range = trial_spawner::player_range(entry);
        let allowed = self.game_rules.values.spawner_blocks_work
            && self.rules.difficulty != Difficulty::Peaceful
            && self.game_rules.values.spawn_mobs;
        let wanted = match was {
            TrialSpawnerState::Inactive => true,
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active => allowed,
            _ => false,
        };
        // Vanilla picks the next as soon as one is wanted, and keeps it.
        if wanted && data.next.is_none() {
            let potentials = trial_spawner::potentials(entry, ominous);
            let drawn = picked(&mut self.entities.random, &potentials);
            data.next = Some(drawn.unwrap_or_else(empty_data));
        }
        let has_creature = data
            .next
            .as_ref()
            .and_then(trial_spawner::creature)
            .is_some()
            || !trial_spawner::potentials(entry, ominous).is_empty();
        let next = match was {
            // Once there is a creature to turn in its cage.
            TrialSpawnerState::Inactive => {
                let id = data.next.as_ref().and_then(trial_spawner::creature);
                match id.and_then(|id| EntityType::from_name(id.as_str())) {
                    Some(_) => TrialSpawnerState::WaitingForPlayers,
                    None => was,
                }
            }
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active if !allowed => {
                data.players.clear();
                data.spawns_at = 0;
                TrialSpawnerState::WaitingForPlayers
            }
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active if !has_creature => {
                TrialSpawnerState::Inactive
            }
            TrialSpawnerState::WaitingForPlayers => {
                self.detect(pos, range, ominous, &mut data);
                match data.players.is_empty() {
                    true => was,
                    false => TrialSpawnerState::Active,
                }
            }
            TrialSpawnerState::Active => {
                self.detect(pos, range, ominous, &mut data);
                was
            }
            _ => was,
        };
        if next != was
            && let Some(new) = state.set(properties::TRIAL_SPAWNER_STATE, next)
        {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
        let shown = before.0 != data.next || before.1 != data.spawns_at;
        if shown || before.2 != data.players {
            self.chunks
                .write_worker(pos, shown, |entry| data.write(entry));
        }
    }

    /// `tryDetectPlayers`: once a second, the survivors within `range`. The first to be found
    /// must be in sight, those who join them need not be.
    fn detect(&mut self, pos @ [x, y, z]: [i32; 3], range: i32, ominous: bool, data: &mut Data) {
        if packed(pos).wrapping_add(self.time) % SCAN != 0 {
            return;
        }
        let first = data.players.is_empty();
        let centre = [x, y, z].map(|c| f64::from(c) + 0.5);
        let found: Vec<u128> = self
            .players
            .values()
            .filter(|playing| {
                let at = playing.player.position;
                let far = (0..3).map(|a| (at[a].floor() - f64::from(pos[a])).powi(2));
                let mode = playing.player.game_mode;
                let out = mode == GameType::Creative || mode == GameType::Spectator;
                if far.sum::<f64>() >= f64::from(range).powi(2) || out || playing.death.buried {
                    return false;
                }
                // Its own block is what a line to its centre ends at.
                !first
                    || clip_collider(&Sight(&self.chunks), playing.eyes(), centre)
                        .is_none_or(|(met, _)| met == pos)
            })
            .map(|playing| playing.uuid)
            .collect();
        let known = data.players.len();
        data.players.extend(found);
        data.players.sort_unstable();
        data.players.dedup();
        if data.players.len() > known {
            data.spawns_at = data.spawns_at.max(self.time + GRACE);
            let event = if ominous { 3019 } else { DETECTED };
            let count = i32::try_from(data.players.len()).unwrap_or(i32::MAX);
            self.level_event(event, [x, y, z], count);
        }
    }
}

#[cfg(test)]
mod tests;
