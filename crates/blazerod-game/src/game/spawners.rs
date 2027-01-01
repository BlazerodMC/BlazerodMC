//! `BaseSpawner.serverTick`: a spawner with a player close by counts down, then makes its
//! creatures around itself.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_world::ChunkPos;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::spawning::place::spawn_bounds;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;
use crate::mob::{Mob, SpawnRule, Species};
use crate::spawner::{self, Rules};

/// The flames and smoke around a spawner which made something.
const SPAWNED_EVENT: i32 = 2004;
/// The puff of smoke of a creature which appears (`spawnAnim`).
const POOF: i8 = 20;
/// The block event which has the players restart its turning.
const RESET_ACTION: u8 = 1;
/// Beyond so many chunks around, the nearby creatures are looked for among all of them.
const MOST_CHUNKS: i32 = 8;
/// The most attempts of a time, and creatures nearby, whatever a spawner says: vanilla has
/// no bound, and a `SpawnCount` of millions would stop the server. A game makes 4 and 6.
const MOST_AT_ONCE: i32 = 256;

/// What an attempt came to.
enum Attempt {
    /// Nothing there: the next is tried.
    Nothing,
    Made,
    /// No more is tried, and the spawner waits for its next time: enough are nearby, or
    /// there is nothing which can be made, as of a species which is not there yet.
    Full,
}

impl Game {
    pub(super) fn tick_spawners(&mut self) {
        if !self.game_rules.values.spawner_blocks_work {
            return;
        }
        // The creatures made can change no block: the list stays as it is.
        for at in 0..self.chunks.spawners().len() {
            self.tick_spawner(at);
        }
    }

    fn tick_spawner(&mut self, at: usize) {
        let Some(placed) = self.chunks.spawners().get(at) else {
            return;
        };
        let pos @ [x, y, z] = placed.pos;
        let range = placed.spawner.player_range;
        let levels = self.tickets.levels(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        });
        if levels.loading > BLOCK_TICKING_LEVEL || levels.simulation > BLOCK_TICKING_LEVEL {
            return;
        }
        if !self.player_within(pos.map(|c| f64::from(c) + 0.5), range) {
            return;
        }
        let random = &mut self.entities.random;
        let Some(placed) = self.chunks.spawner_mut(at) else {
            return;
        };
        placed.dirty = true;
        if placed.spawner.delay == -1 {
            let anew = placed.spawner.wait(random);
            self.spawner_waits(at, anew);
        }
        let Some(placed) = self.chunks.spawner_mut(at) else {
            return;
        };
        if placed.spawner.delay > 0 {
            placed.spawner.delay -= 1;
            return;
        }
        let data = placed.spawner.next(&mut self.entities.random).clone();
        let (count, spread, most) = (
            placed.spawner.count.min(MOST_AT_ONCE),
            placed.spawner.range,
            placed.spawner.max_nearby.min(MOST_AT_ONCE),
        );
        let mut made = false;
        for _ in 0..count {
            match self.attempt([x, y, z], &data, spread, most) {
                Attempt::Nothing => {}
                Attempt::Made => made = true,
                Attempt::Full => {
                    made = true;
                    break;
                }
            }
        }
        if made {
            let random = &mut self.entities.random;
            let Some(placed) = self.chunks.spawner_mut(at) else {
                return;
            };
            let anew = placed.spawner.wait(random);
            self.spawner_waits(at, anew);
        }
    }

    /// Tells the players of a spawner which has started to wait.
    fn spawner_waits(&mut self, at: usize, anew: bool) {
        let Some(placed) = self.chunks.spawners().get(at) else {
            return;
        };
        let pos = placed.pos;
        if anew {
            self.chunks.show_spawner(pos);
        }
        self.block_event(pos, Block::SPAWNER, RESET_ACTION, 0);
    }

    /// `hasNearbyAlivePlayer`: a negative range is no limit.
    fn player_within(&self, at: [f64; 3], range: i32) -> bool {
        self.players.values().any(|playing| {
            let away = (0..3).map(|axis| (playing.player.position[axis] - at[axis]).powi(2));
            playing.player.game_mode != GameType::Spectator
                && !playing.death.buried
                && (range < 0 || away.sum::<f64>() < f64::from(range).powi(2))
        })
    }

    /// One of the creatures of a time.
    fn attempt(&mut self, [x, y, z]: [i32; 3], data: &Compound, spread: i32, most: i32) -> Attempt {
        let entity = spawner::entity_of(data);
        let id = entity.and_then(|entity| Identifier::from_nbt(entity.get("id")?));
        // Nothing to make: it waits for its next time.
        let (Some(entity), Some(id)) = (entity, id) else {
            return Attempt::Full;
        };
        if blazerod_data::EntityType::from_name(id.as_str()).is_none() {
            return Attempt::Full;
        }
        let Some(species) = Species::of(id.as_str()) else {
            return Attempt::Full;
        };
        let position = match given_position(entity) {
            Some(position) => position,
            None => {
                let random = &mut self.entities.random;
                let spread = f64::from(spread);
                let dx = (random.next_double() - random.next_double()) * spread;
                let dy = random.next_int_bounded(3) - 1;
                let dz = (random.next_double() - random.next_double()) * spread;
                [
                    f64::from(x) + dx + 0.5,
                    f64::from(y + dy),
                    f64::from(z) + dz + 0.5,
                ]
            }
        };
        let block = position.map(|c| c.floor() as i32);
        let bounds = spawn_bounds(species, position);
        // A chunk which is not there has nothing to stand in.
        if self
            .chunks
            .block_state(block[0], block[1], block[2])
            .is_none()
            || self.hemmed(species, position)
        {
            return Attempt::Nothing;
        }
        if !species.peaceful && self.rules.difficulty == Difficulty::Peaceful {
            return Attempt::Nothing;
        }
        let allowed = match spawner::rules_of(data) {
            Some(rules) => self.light_allows(&rules, block),
            // A spawner asks nothing of the ground under a monster (`checkMobSpawnRules`).
            None => match species.spawn_rule {
                Some(
                    SpawnRule::Monster
                    | SpawnRule::SurfaceMonster
                    | SpawnRule::ColdMonster
                    | SpawnRule::Drowned,
                ) => self.dark_enough(block),
                Some(
                    SpawnRule::Animal
                    | SpawnRule::Strider
                    | SpawnRule::ZombifiedPiglin
                    | SpawnRule::Piglin
                    | SpawnRule::Ghast,
                ) => self.rule_holds(species, block),
                Some(SpawnRule::Slime | SpawnRule::MagmaCube | SpawnRule::AnyLight) | None => true,
            },
        };
        if !allowed {
            return Attempt::Nothing;
        }
        if self.nearby(species, [x, y, z], spread) >= usize::try_from(most).unwrap_or(0) {
            return Attempt::Full;
        }
        let yaw = self.entities.random.next_float() * 360.0;
        if !self.unobstructed(species, bounds) {
            return Attempt::Nothing;
        }
        let Some(mut creature) = self.spawner_creature(species, &id, entity, position, yaw) else {
            return Attempt::Full;
        };
        if self.entities.store.holds(creature.uuid()) {
            return Attempt::Full;
        }
        let made = self.last_entity_id;
        if let Entity::Mob(mob) = &mut creature {
            self.dress_mob([x, y, z], data, mob);
        }
        self.add_entity(creature);
        self.level_event(SPAWNED_EVENT, [x, y, z], 0);
        let poof = EntityEvent {
            entity_id: made,
            event: POOF,
        };
        self.send_to_viewers(made, &Clientbound::EntityEvent(poof));
        Attempt::Made
    }

    /// `Mob.equip`: puts on `mob` what the table of the spawn data `data` gives, over what it
    /// was made with.
    pub(super) fn dress_mob(&mut self, pos: [i32; 3], data: &Compound, mob: &mut Mob) {
        let Some((table, chances)) = spawner::equipment_of(data) else {
            return;
        };
        let stacks = self.reward(pos, &table, None, false);
        let tag = |key| match mob.tag(key) {
            Some(Tag::Compound(held)) => held.clone(),
            _ => Compound::new(),
        };
        let (mut equipment, mut dropped) = (tag("equipment"), tag("drop_chances"));
        for (slot, stack) in spawner::worn(stacks) {
            equipment.insert(slot, Tag::Compound(stack.entry()));
            if let Some(&(_, chance)) = chances.iter().find(|(of, _)| *of == slot) {
                dropped.insert(slot, Tag::Float(chance));
            }
        }
        if !equipment.is_empty() {
            mob.set_tag("equipment", Tag::Compound(equipment));
        }
        if !dropped.is_empty() {
            mob.set_tag("drop_chances", Tag::Compound(dropped));
        }
    }

    /// The creature `entity` says, at `position`: one of which only the kind is said is made
    /// as `finalizeSpawn` does. `None` if what is said of it does not load.
    pub(super) fn spawner_creature(
        &mut self,
        species: &'static Species,
        id: &Identifier,
        entity: &Compound,
        position: [f64; 3],
        yaw: f32,
    ) -> Option<Entity> {
        if entity.len() == 1 {
            let mut mob = self.new_mob(species, position);
            (mob.yaw, mob.head_yaw) = (yaw, yaw);
            return Some(Entity::from(mob));
        }
        let mut data = entity.clone();
        data.insert("id", Tag::String(id.as_str().into()));
        data.insert("Pos", Tag::List(position.map(Tag::Double).to_vec()));
        let rotation = vec![Tag::Float(yaw), Tag::Float(0.0)];
        data.insert("Rotation", Tag::List(rotation));
        let spare = self.random_uuid();
        let loaded = Entity::load(self.last_entity_id + 1, &data, spare)?;
        self.last_entity_id += 1;
        Some(loaded)
    }

    /// `CustomSpawnRules.isValidPosition`: the light of blocks, and that of the sky as the
    /// hour and the weather leave it.
    pub(super) fn light_allows(&self, rules: &Rules, [x, y, z]: [i32; 3]) -> bool {
        let sky = i32::from(self.chunks.sky_light(x, y, z)) - i32::from(self.sky_darken());
        rules
            .block_light
            .contains(&i32::from(self.chunks.block_light(x, y, z)))
            && rules.sky_light.contains(&sky.max(0))
    }

    /// The creatures of this species around the spawner at `pos`, as far as `spread`.
    fn nearby(&self, species: &Species, pos: [i32; 3], spread: i32) -> usize {
        let around = Bounds {
            min: pos.map(|c| f64::from(c) - f64::from(spread)),
            max: pos.map(|c| f64::from(c) + 1.0 + f64::from(spread)),
        };
        let counted = |entity: &Entity| {
            let Entity::Mob(mob) = entity else {
                return false;
            };
            let bounds = mob.bounds();
            mob.species.kind == species.kind
                && (0..3).all(|a| bounds.min[a] < around.max[a] && bounds.max[a] > around.min[a])
        };
        let store = &self.entities.store;
        let chunks = |axis: usize| {
            // A creature reaches a little out of the chunk it is filed in.
            let low = (around.min[axis] - 2.0).floor() as i32 >> 4;
            low..=((around.max[axis] + 2.0).floor() as i32 >> 4)
        };
        if spread.saturating_abs() > MOST_CHUNKS * 16 {
            return store.live().filter(|entry| counted(&entry.entity)).count();
        }
        chunks(0)
            .flat_map(|x| chunks(2).map(move |z| [x, z]))
            .flat_map(|at| store.in_chunk(at))
            .filter(|&at| counted(&store.entry(at).entity))
            .count()
    }
}

/// `Pos` of what is to be made, if it says a place.
pub(super) fn given_position(entity: &Compound) -> Option<[f64; 3]> {
    match entity.get("Pos") {
        Some(Tag::List(list)) => match list.as_slice() {
            [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some([*x, *y, *z]),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests;
