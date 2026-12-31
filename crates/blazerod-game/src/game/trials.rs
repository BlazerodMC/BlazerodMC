//! The trial spawner, so far: it wakes for the players who come within its range and in its
//! sight, and makes its creatures, more of them for more players.

use blazerod_data::properties::{self, TrialSpawnerState};
use blazerod_data::{Block, BlockState, EntityType, MobEffect, SoundEvent};
use blazerod_nbt::Compound;
use blazerod_protocol::Identifier;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Game;
use super::place::BLOCKS_SOURCE;
use super::spawners::given_position;
use super::spawning::place::{room_bounds, spawn_bounds};
use super::vaults::{MOUTH, SPREAD};
use crate::collision::{BlockView, Collider, Mover};
use crate::effect::Instance;
use crate::entities::Entity;
use crate::loaded_chunks::LoadedChunks;
use crate::mob::{SpawnRule, Species};
use crate::raycast::clip_collider;
use crate::spawner::{self, empty_data};
use crate::trial_spawner::{self, Data, Waves};
use crate::world_change::UPDATE_ALL;

/// Level events of players found, the data being how many are known.
const DETECTED: i32 = 3013;
/// The ticks between two looks for players.
const SCAN: i64 = 20;
/// The ticks a player newly found has before the next creature.
const GRACE: i64 = 40;
/// Level event of an omen taken: at the player, then with 1 at the spawner.
const OMINOUS_EVENT: i32 = 3020;
/// The ticks before the first item an ominous spawner drops on a player, and between two.
const BETWEEN_ITEMS: i64 = 160;
/// How long a trial omen lasts for each level of the bad omen it was.
const TRIAL_OMEN_TICKS: i32 = 18_000;
/// Level event of rewards thrown out.
const REWARDED: i32 = 3014;
/// The ticks between the last creature dead and the shutter opening.
const SHUTTER_DELAY: i64 = 40;
/// The ticks between two players rewarded.
const BETWEEN_REWARDS: i64 = 30;
/// A creature further than this from its spawner is no longer counted.
const TRACKED: f64 = 47.0;
/// Level events of a creature made, at the spawner and where it appears.
const SPAWNED: [i32; 2] = [3011, 3012];

/// The species of the creature of a `SpawnData`, if the server has it.
fn species(data: &Compound) -> Option<&'static Species> {
    Species::of(trial_spawner::creature(data)?.as_str())
}

/// `BlockPos.asLong`.
fn packed([x, y, z]: [i32; 3]) -> i64 {
    let part = |value: i32, bits: u32| i64::from(value) & ((1 << bits) - 1);
    part(x, 26) << 38 | part(z, 26) << 12 | part(y, 12)
}

/// `WeightedList.getRandom`: no draw without a weight.
fn picked<T: Clone>(random: &mut LegacyRandom, potentials: &[(i32, T)]) -> Option<T> {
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

/// The world as it is looked through (`ClipContext.Block.VISUAL`): glass and bars hide
/// nothing. Of the other blocks the collision shape does, which powder snow has none of.
struct Sight<'a>(&'a LoadedChunks);

impl BlockView for Sight<'_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let state = self.0.block_state(x, y, z)?;
        let block = state.block();
        let name = block.name();
        let clear = block.placement() == "WaterloggedTransparentBlock"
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
        let allowed = self.game_rules.values.spawner_blocks_work
            && self.rules.difficulty != Difficulty::Peaceful
            && self.game_rules.values.spawn_mobs;
        // Between two looks for players, one which waits for them has nothing to do.
        if was == TrialSpawnerState::WaitingForPlayers
            && allowed
            && !self.looks_now(pos)
            && entry.get("spawn_data").is_some()
            && entry.get("current_mobs").is_none()
        {
            return;
        }
        let ominous = state.get(properties::OMINOUS) == Some(true);
        // One cooling down with nobody and nothing to count only waits for its time, or looks
        // for an omen if it may still take one.
        if was == TrialSpawnerState::Cooldown
            && (ominous || !self.looks_now(pos))
            && entry.get("current_mobs").is_none()
            && entry.get("registered_players").is_none()
            && self.time < trial_spawner::cooldown_ends_at(entry)
        {
            return;
        }
        let mut data = Data::read(entry);
        let before = data.clone();
        let range = trial_spawner::player_range(entry);
        let rewards = match was {
            TrialSpawnerState::EjectingReward => trial_spawner::rewards(entry, ominous),
            _ => Vec::new(),
        };
        let waves = Waves::read(entry, ominous);
        let cooldown = trial_spawner::cooldown_length(entry);
        // `shouldMobBeUntracked`.
        let counted = data.mobs.len();
        data.mobs.retain(|&uuid| self.still_fights(uuid, pos));
        if data.mobs.len() < counted {
            data.spawns_at = self.time + i64::from(waves.between);
        }
        let wanted = match was {
            TrialSpawnerState::Inactive => true,
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active => allowed,
            _ => false,
        };
        // The list of the config is copied only when a creature may be drawn from it.
        let next_known = data.next.as_ref().and_then(species).is_some();
        let additional = data.players.len().saturating_sub(1);
        let may_draw = match was {
            TrialSpawnerState::Inactive | TrialSpawnerState::WaitingForPlayers => true,
            TrialSpawnerState::Active => {
                !next_known
                    || (self.time >= data.spawns_at && data.mobs.len() < waves.at_once(additional))
            }
            _ => false,
        };
        let potentials = if may_draw {
            trial_spawner::potentials(entry, ominous)
        } else {
            Vec::new()
        };
        // What the server does not have is left out, unless it is all there is.
        let mut known = potentials.clone();
        known.retain(|potential| species(&potential.1).is_some());
        // Vanilla picks the next as soon as one is wanted, and keeps it.
        let lacking = data
            .next
            .as_ref()
            .is_some_and(|next| species(next).is_none() && !known.is_empty());
        if wanted && (data.next.is_none() || lacking) {
            let from = if known.is_empty() {
                &potentials
            } else {
                &known
            };
            let drawn = picked(&mut self.entities.random, from);
            data.next = Some(drawn.unwrap_or_else(empty_data));
        }
        let shown = data.next.as_ref().and_then(trial_spawner::creature);
        let has_creature = shown.is_some() || !potentials.is_empty();
        // One whose creatures the server all lacks waits, and wakes for nobody.
        let can_make = !known.is_empty() || next_known;
        let mut turned = false;
        let next = match was {
            // Once there is a creature to turn in its cage.
            TrialSpawnerState::Inactive => {
                let id = data.next.as_ref().and_then(trial_spawner::creature);
                match id.and_then(|id| EntityType::from_name(id.as_str())) {
                    Some(_) => {
                        for potential in &potentials {
                            if species(&potential.1).is_none() {
                                let id = trial_spawner::creature(&potential.1);
                                let id = id.as_ref().map_or("?", Identifier::as_str);
                                log::warn!("trial spawner at {pos:?}: {id} is left out");
                            }
                        }
                        TrialSpawnerState::WaitingForPlayers
                    }
                    None => was,
                }
            }
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active if !allowed => {
                // `resetStatistics`.
                data.players.clear();
                (data.total, data.spawns_at, data.cooldown_ends_at) = (0, 0, 0);
                TrialSpawnerState::WaitingForPlayers
            }
            TrialSpawnerState::WaitingForPlayers | TrialSpawnerState::Active if !has_creature => {
                TrialSpawnerState::Inactive
            }
            TrialSpawnerState::WaitingForPlayers if !can_make => was,
            TrialSpawnerState::WaitingForPlayers => {
                turned = self.detect(pos, range, ominous, false, &mut data);
                match data.players.is_empty() {
                    true => was,
                    false => TrialSpawnerState::Active,
                }
            }
            TrialSpawnerState::Active => {
                // Those found now count from the next tick.
                turned = self.detect(pos, range, ominous, false, &mut data);
                if ominous {
                    self.hang_item(pos, range, &mut data);
                }
                if data.total >= waves.total(additional) {
                    match data.mobs.is_empty() {
                        true => {
                            data.cooldown_ends_at = self.time + i64::from(cooldown);
                            (data.total, data.spawns_at) = (0, 0);
                            TrialSpawnerState::WaitingForRewardEjection
                        }
                        false => was,
                    }
                } else {
                    if self.time >= data.spawns_at
                        && data.mobs.len() < waves.at_once(additional)
                        && let Some(uuid) = self.trial_creature(pos, ominous, &waves, &data)
                    {
                        data.mobs.push(uuid);
                        data.mobs.sort_unstable();
                        data.total += 1;
                        data.spawns_at = self.time + i64::from(waves.between);
                        if let Some(drawn) = picked(&mut self.entities.random, &known) {
                            data.next = Some(drawn);
                        }
                    }
                    was
                }
            }
            TrialSpawnerState::WaitingForRewardEjection => {
                let won = data.cooldown_ends_at - i64::from(cooldown);
                if self.time >= won + SHUTTER_DELAY {
                    self.trial_sound(pos, SoundEvent::BLOCK_TRIAL_SPAWNER_OPEN_SHUTTER);
                    TrialSpawnerState::EjectingReward
                } else {
                    was
                }
            }
            TrialSpawnerState::EjectingReward => {
                let won = data.cooldown_ends_at - i64::from(cooldown);
                if (self.time - won) % BETWEEN_REWARDS != 0 {
                    was
                } else if data.players.is_empty() {
                    self.trial_sound(pos, SoundEvent::BLOCK_TRIAL_SPAWNER_CLOSE_SHUTTER);
                    data.ejecting = None;
                    TrialSpawnerState::Cooldown
                } else {
                    // One table for all the players of a fight, drawn for each.
                    if data.ejecting.is_none() {
                        data.ejecting = picked(&mut self.entities.random, &rewards);
                    }
                    if let Some(table) = &data.ejecting {
                        self.throw_reward(pos, table);
                    }
                    data.players.remove(0);
                    was
                }
            }
            TrialSpawnerState::Cooldown => {
                // Only an omen wakes one cooling down.
                if !ominous {
                    turned = self.detect(pos, range, ominous, true, &mut data);
                }
                if !data.players.is_empty() {
                    (data.total, data.spawns_at) = (0, 0);
                    TrialSpawnerState::Active
                } else if self.time >= data.cooldown_ends_at {
                    // `reset`.
                    data = Data {
                        ejecting: data.ejecting.take(),
                        ..Data::default()
                    };
                    TrialSpawnerState::WaitingForPlayers
                } else {
                    was
                }
            }
        };
        let mut new = state;
        if next != was {
            new = new
                .set(properties::TRIAL_SPAWNER_STATE, next)
                .unwrap_or(new);
        }
        if turned {
            new = new.set(properties::OMINOUS, true).unwrap_or(new);
        }
        // `removeOminous`, at the end of the cooldown.
        if was == TrialSpawnerState::Cooldown && next == TrialSpawnerState::WaitingForPlayers {
            new = new.set(properties::OMINOUS, false).unwrap_or(new);
        }
        if new != state {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
        if data != before {
            let seen = data.next != before.next || data.spawns_at != before.spawns_at;
            self.chunks
                .write_worker(pos, seen, |entry| data.write(entry));
        }
    }

    fn trial_sound(&mut self, [x, y, z]: [i32; 3], sound: SoundEvent) {
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 1.0, 1.0);
    }

    /// `ejectReward`: what the table `name` gives, thrown up out of the spawner.
    fn throw_reward(&mut self, pos @ [x, y, z]: [i32; 3], name: &str) {
        let stacks = self.reward(pos, name, None, false);
        if stacks.is_empty() {
            return;
        }
        let at = [f64::from(x) + 0.5, f64::from(y) + MOUTH, f64::from(z) + 0.5];
        for stack in stacks {
            self.toss(at, [0.0, 1.0, 0.0], SPREAD, stack);
        }
        self.level_event(REWARDED, pos, 0);
    }

    /// Whether the creature of `uuid` is alive and still close to the spawner at `pos`.
    fn still_fights(&self, uuid: u128, pos: [i32; 3]) -> bool {
        self.entities.store.by_uuid(uuid).is_some_and(|entity| {
            let at = entity.body().position;
            let away = (0..3).map(|a| (at[a].floor() - f64::from(pos[a])).powi(2));
            let dead = matches!(entity, Entity::Mob(mob) if mob.dead());
            !dead && away.sum::<f64>() <= TRACKED * TRACKED
        })
    }

    /// `spawnMob`: the next creature, somewhere around the spawner with room and in its sight.
    /// Light is not asked of those of a trial spawner.
    fn trial_creature(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        ominous: bool,
        waves: &Waves,
        data: &Data,
    ) -> Option<u128> {
        let next = data.next.as_ref()?;
        let entity = spawner::entity_of(next)?;
        let id = trial_spawner::creature(next)?;
        let species = species(next)?;
        let position = given_position(entity).unwrap_or_else(|| {
            let random = &mut self.entities.random;
            let spread = f64::from(waves.spawn_range);
            let dx = (random.next_double() - random.next_double()) * spread;
            let dy = random.next_int_bounded(3) - 1;
            let dz = (random.next_double() - random.next_double()) * spread;
            [
                f64::from(x) + dx + 0.5,
                f64::from(y + dy),
                f64::from(z) + dz + 0.5,
            ]
        });
        let block = position.map(|c| c.floor() as i32);
        let bounds = spawn_bounds(species, position);
        let room = room_bounds(species, position);
        let there = self.chunks.block_state(block[0], block[1], block[2]);
        let centre = pos.map(|c| f64::from(c) + 0.5);
        if there.is_none()
            || Collider::default().touches(&self.chunks, Mover::default(), room)
            || clip_collider(&Sight(&self.chunks), position, centre)
                .is_some_and(|(met, _)| met != pos)
        {
            return None;
        }
        let allowed = match spawner::rules_of(next) {
            Some(rules) => self.light_allows(&rules, block),
            None => match species.spawn_rule {
                Some(SpawnRule::Animal) => self.rule_holds(species, block),
                _ => true,
            },
        };
        if !allowed {
            return None;
        }
        let yaw = self.entities.random.next_float() * 360.0;
        if !self.unobstructed(bounds) {
            return None;
        }
        let mut creature = self.spawner_creature(species, &id, entity, position, yaw)?;
        if let Entity::Mob(mob) = &mut creature {
            mob.persistent = true;
            self.dress_mob(pos, next, mob);
        }
        let uuid = creature.uuid();
        if self.entities.store.holds(uuid) {
            return None;
        }
        self.add_entity(creature);
        self.level_event(SPAWNED[0], [x, y, z], i32::from(ominous));
        self.level_event(SPAWNED[1], block, i32::from(ominous));
        Some(uuid)
    }

    /// The one tick of each second on which the spawner at `pos` looks for players.
    fn looks_now(&self, pos: [i32; 3]) -> bool {
        packed(pos).wrapping_add(self.time) % SCAN == 0
    }

    /// `tryDetectPlayers`: counts those newly found, and whether an omen of one of those in
    /// sight turned the spawner ominous. One which is `cooling` counts them only then.
    fn detect(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        range: i32,
        ominous: bool,
        cooling: bool,
        data: &mut Data,
    ) -> bool {
        if !self.looks_now(pos) {
            return false;
        }
        let first = data.players.is_empty();
        let centre = [x, y, z].map(|c| f64::from(c) + 0.5);
        let mut near: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, playing)| {
                let at = playing.player.position;
                let far = (0..3).map(|a| (at[a].floor() - f64::from(pos[a])).powi(2));
                let mode = playing.player.game_mode;
                let out = mode == GameType::Creative || mode == GameType::Spectator;
                far.sum::<f64>() < f64::from(range).powi(2) && !out && !playing.death.buried
            })
            .map(|(&id, _)| id)
            .collect();
        near.sort_unstable();
        // Its own block is what a line to its centre ends at.
        let seen = |id: &i32| {
            clip_collider(&Sight(&self.chunks), self.players[id].eyes(), centre)
                .is_none_or(|(met, _)| met == pos)
        };
        let in_sight: Vec<i32> = match first || !ominous {
            true => near.iter().copied().filter(seen).collect(),
            false => Vec::new(),
        };
        let turned = !ominous && self.take_omen(pos, &in_sight, data);
        if cooling && !turned {
            return false;
        }
        let found = if first { &in_sight } else { &near };
        let found: Vec<u128> = found.iter().map(|id| self.players[id].uuid).collect();
        let known = data.players.len();
        data.players.extend(found);
        data.players.sort_unstable();
        data.players.dedup();
        if data.players.len() > known {
            data.spawns_at = data.spawns_at.max(self.time + GRACE);
            if !turned {
                let event = if ominous { 3019 } else { DETECTED };
                let count = i32::try_from(data.players.len()).unwrap_or(i32::MAX);
                self.level_event(event, [x, y, z], count);
            }
        }
        turned
    }

    /// `findPlayerWithOminousEffect` and `applyOminous`: the first trial omen is taken before
    /// the last bad one, which becomes a trial omen.
    fn take_omen(&mut self, pos: [i32; 3], in_sight: &[i32], data: &mut Data) -> bool {
        let holds = |id: &i32, effect| self.players[id].player.effects.get(effect).is_some();
        let trial = in_sight.iter().find(|id| holds(id, MobEffect::TRIAL_OMEN));
        let mut late = in_sight.iter().rev();
        let bad = || late.find(|id| holds(id, MobEffect::BAD_OMEN));
        let Some(&id) = trial.or_else(bad) else {
            return false;
        };
        let playing = &self.players[&id];
        let eyes = playing.eyes().map(|c| c.floor() as i32);
        let effects = &playing.player.effects;
        if effects.get(MobEffect::TRIAL_OMEN).is_none()
            && let Some(bad) = effects.get(MobEffect::BAD_OMEN)
        {
            let duration = TRIAL_OMEN_TICKS * (i32::from(bad.amplifier) + 1);
            self.remove_effect(id, MobEffect::BAD_OMEN);
            self.add_effect(id, MobEffect::TRIAL_OMEN, Instance::new(duration, 0));
        }
        self.level_event(OMINOUS_EVENT, eyes, 0);
        self.level_event(OMINOUS_EVENT, pos, 1);
        self.restart_ominous(pos, data);
        true
    }

    /// `resetAfterBecomingOminous`: the creatures of the fight go, and it starts again.
    fn restart_ominous(&mut self, pos: [i32; 3], data: &mut Data) {
        let mut gone = Vec::new();
        for uuid in data.mobs.drain(..) {
            if let Some(mob) = self.entities.store.by_uuid(uuid) {
                gone.push((mob.id(), mob.body().position.map(|c| c.floor() as i32)));
            }
        }
        for (id, at) in gone {
            self.level_event(SPAWNED[1], at, 0);
            self.remove_entities(&[id]);
        }
        let Some(entry) = self.chunks.worker_entry(pos) else {
            return;
        };
        if !trial_spawner::potentials(entry, true).is_empty() {
            data.next = None;
        }
        let between = Waves::read(entry, true).between;
        data.total = 0;
        data.spawns_at = self.time + i64::from(between);
        data.cooldown_ends_at = self.time + BETWEEN_ITEMS;
    }
}

mod items;
#[cfg(test)]
mod tests;
