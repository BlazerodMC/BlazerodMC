//! Spawn eggs (`SpawnEggItem`, `SpawnMobDispenseBehavior`): used on a block, on water or lava,
//! on a creature of their kind, on a spawner, and by a dispenser. Which creatures there are is
//! [`Species`]; an egg of another kind does nothing and is not used up, but on a spawner or a
//! trial spawner, which takes it as vanilla's does.

use blazerod_data::properties::{self, TrialSpawnerState};
use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::{BlockPos, Identifier};
use blazerod_text::Text;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::RandomSource;

use super::buckets::view;
use super::place::{Click, towards};
use super::prediction::chunk_of;
use super::{Game, Playing};
use crate::body::Body;
use crate::collision::{BlockView, Mover};
use crate::entities::Entity;
use crate::inventory::{Slot, Stack};
use crate::mob::{BABY_AGE, Mob, Species};
use crate::raycast;
use crate::trial_spawner::override_entity;
use crate::world_change::UPDATE_ALL;

/// `blockInteractionRange`, which creative widens.
const RANGE: f64 = 4.5;
const CREATIVE_RANGE: f64 = 0.5;

fn component<'a>(stack: &'a Stack, name: &str) -> Option<&'a Tag> {
    stack.kind.components()?.get(name)
}

fn full(id: &Tag) -> Option<String> {
    Some(Identifier::from_nbt(id)?.as_str().to_owned())
}

/// `TypedEntityData.getType` of the egg `stack`, `None` for any other item.
pub(super) fn egg_type(stack: &Stack) -> Option<String> {
    let usual = stack.kind.item.name().strip_suffix("_spawn_egg")?;
    match component(stack, "minecraft:entity_data") {
        Some(Tag::Compound(data)) => full(data.get("id")?),
        _ => {
            let removed = component(stack, "!minecraft:entity_data").is_some();
            (!removed).then(|| usual.to_owned())
        }
    }
}

/// `CompoundTag.merge`: compounds are merged key by key, anything else is replaced.
fn merge(into: &mut Compound, from: &Compound) {
    for (key, value) in from.iter() {
        match (into.get(&key.to_string_lossy()), value) {
            (Some(Tag::Compound(old)), Tag::Compound(new)) => {
                let mut both = old.clone();
                merge(&mut both, new);
                into.insert(key.clone(), Tag::Compound(both));
            }
            _ => {
                into.insert(key.clone(), value.clone());
            }
        }
    }
}

/// What the egg gives to the creature it makes: its components (`applyComponentsFromItemStack`)
/// and, with `data`, its `entity_data` (`updateCustomEntityTag`).
fn dressed(mob: Mob, stack: &Stack, data: bool) -> Mob {
    let mut over = Compound::new();
    let kind = mob.species.kind.name();
    let mut give = |component_name: &str, key: &str| {
        if let Some(value) = component(stack, component_name) {
            over.insert(key, value.clone());
        }
    };
    give("minecraft:custom_name", "CustomName");
    give("minecraft:custom_data", "data");
    if mob.species.variants.is_some() {
        give(&format!("{kind}/variant"), "variant");
        give(&format!("{kind}/sound_variant"), "sound_variant");
    }
    if data && let Some(Tag::Compound(entity)) = component(stack, "minecraft:entity_data") {
        merge(&mut over, entity);
    }
    if over.is_empty() {
        return mob;
    }
    let mut saved = mob.save();
    merge(&mut saved, &over);
    // The type and the identifier stay those of the new creature.
    saved.insert("id", Tag::String(kind.into()));
    saved.insert(
        "UUID",
        mob.save().get("UUID").cloned().unwrap_or(Tag::Byte(0)),
    );
    Mob::load(mob.id, &saved, mob.uuid).unwrap_or(mob)
}

impl Playing {
    pub(super) fn holds_egg(&mut self, offhand: bool) -> bool {
        let held = self.held(offhand);
        held.is_some_and(|stack| egg_type(&stack).is_some())
    }
}

impl Game {
    /// The species the egg `stack` makes now: `None` for one we lack, and for one which the
    /// peaceful difficulty keeps away (`EntityType.canSpawn`).
    fn egg_species(&self, stack: &Stack) -> Option<&'static Species> {
        let species = Species::of(&egg_type(stack)?)?;
        let peaceful = self.rules.difficulty == Difficulty::Peaceful;
        (species.peaceful || !peaceful).then_some(species)
    }

    /// `EntityType.spawn` in the cell `cell`: false if nothing came of it. With `settle`, the
    /// creature is let down onto what is in the cell, from one block higher up too if the cell
    /// was reached through the top of the block below (`getYOffset`).
    pub(super) fn spawn_from_egg(
        &mut self,
        stack: &Stack,
        cell @ [x, y, z]: [i32; 3],
        settle: Option<bool>,
    ) -> bool {
        let Some(species) = self.egg_species(stack) else {
            return false;
        };
        if self.chunks.get(chunk_of(BlockPos { x, y, z })).is_none() {
            return false;
        }
        let mut at = cell.map(f64::from);
        at[0] += 0.5;
        at[2] += 0.5;
        if let Some(moved_up) = settle {
            let [width, height, _] = species.size[0];
            let above = [at[0], at[1] + 1.0, at[2]];
            let body = Body::alive(width.into(), height.into(), above, [0.0; 3]);
            let down = [0.0, if moved_up { -2.0 } else { -1.0 }, 0.0];
            let mover = Mover::default();
            let fall = self
                .collider
                .movement(&self.chunks, mover, body.bounds(), down, false, 0.0);
            at[1] += 1.0 + fall.movement[1];
        }
        let turn = self.entities.random.next_float() * 360.0;
        let yaw = if turn >= 180.0 { turn - 360.0 } else { turn };
        let mut mob = self.new_mob(species, at);
        (mob.yaw, mob.head_yaw, mob.control.body_yaw) = (yaw, yaw, yaw);
        mob.born_of_an_egg();
        let mut mob = dressed(mob, stack, true);
        // Heard at the end of the tick, with what the others are heard to do.
        mob.play_ambient();
        self.add_entity(Entity::from(mob));
        true
    }

    /// `spawnOffspringFromSpawnEgg`: a young one where `parent` is, if the egg is of its kind.
    pub(super) fn young_from_egg(&mut self, parent: i32, stack: &Stack) -> bool {
        let species = self.egg_species(stack);
        let Some(parent) = self.entities.store.get::<Mob>(parent) else {
            return false;
        };
        let (at, variant, kind) = (parent.position, parent.variant, parent.species.kind);
        let color = parent.color();
        let villager = parent.villager().then(|| parent.clone());
        let has_young = |species: &&Species| species.ages() || species.young_flag;
        let fits = species.filter(|species| species.kind == kind);
        let Some(species) = fits.filter(has_young) else {
            return false;
        };
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut mob = Mob::new(species, self.last_entity_id, uuid, at);
        if species.ages() {
            // `getBreedOffspring`, of the parent with itself.
            mob.variant = variant;
            mob.set_age(BABY_AGE);
            if species.wool {
                mob.set_color(self.mixed_color(color, color));
            }
        } else {
            mob.set_age(-1);
        }
        if let Some(parent) = villager {
            let biome = self.biome_at(at.map(|c| c.floor() as i32));
            mob.born_to(&parent, biome, self.entities.random.next_double());
        }
        mob.born_of_an_egg();
        let mut mob = dressed(mob, stack, false);
        // `Hoglin.getBreedOffspring`.
        mob.persistent |= species.kind == EntityType::HOGLIN;
        if species.young_flag {
            // `Zombie.onOffspringSpawnedFromEgg`.
            let special = self.special_difficulty(at);
            let picks_up = self.entities.random.next_float() < 0.55 * special;
            mob.set_tag("CanPickUpLoot", Tag::Byte(picks_up.into()));
        }
        self.add_entity(Entity::from(mob));
        true
    }

    /// One item less in `slot`, but for one who has no end of them.
    pub(super) fn use_up(&mut self, id: i32, slot: usize) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.abilities.instabuild {
            return;
        }
        let held = &mut playing.player.inventory_mut().slots[slot];
        match held {
            Slot::Stack(stack) if stack.count > 1 => stack.count -= 1,
            _ => *held = Slot::Empty,
        }
        playing.send_slots(&[slot]);
    }

    /// `SpawnEggItem.useOn`, with the egg of `slot`.
    pub(super) fn egg_on_block(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let Slot::Stack(stack) = &playing.player.inventory_mut().slots[slot] else {
            return false;
        };
        let (stack, who) = (stack.clone(), playing.uuid);
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let used = if matches!(state.block(), Block::SPAWNER | Block::TRIAL_SPAWNER) {
            let op = self.commands.operators.contains_key(&who);
            self.fill_spawner(id, [x, y, z], &stack, op)
        } else {
            let empty = state.collision_shape().is_empty();
            let face = towards(click.face);
            let cell = if empty {
                [x, y, z]
            } else {
                face.from([x, y, z])
            };
            let moved_up = !empty && face == crate::block::Direction::Up;
            self.spawn_from_egg(&stack, cell, Some(moved_up))
        };
        if used {
            self.use_up(id, slot);
        }
        used
    }

    /// The creature which the spawner or trial spawner at `pos` shows and would spawn becomes that
    /// of the egg.
    /// An operator's egg gives it its `entity_data` too. With the rule `spawner_blocks_work`
    /// off, `id` is told so and keeps the egg.
    fn fill_spawner(&mut self, id: i32, pos: [i32; 3], stack: &Stack, op: bool) -> bool {
        let Some(kind) = egg_type(stack) else {
            return false;
        };
        let banned = self.rules.difficulty == Difficulty::Peaceful
            && Species::of(&kind).is_some_and(|species| !species.peaceful);
        if banned {
            return false;
        }
        if !self.game_rules.values.spawner_blocks_work {
            self.tell(id, &Text::translatable("advMode.notEnabled.spawner"));
            return false;
        }
        let data = match component(stack, "minecraft:entity_data") {
            Some(Tag::Compound(data)) if op => Some(data),
            _ => None,
        };
        let [x, y, z] = pos;
        if let Some(state) = self.chunks.block_state(x, y, z)
            && state.block() == Block::TRIAL_SPAWNER
        {
            let mut entity = data.cloned().unwrap_or_default();
            entity.insert("id", Tag::String(kind.as_str().into()));
            self.chunks
                .write_worker(pos, true, |entry| override_entity(entry, entity));
            let inactive = TrialSpawnerState::Inactive;
            if let Some(new) = state.set(properties::TRIAL_SPAWNER_STATE, inactive) {
                self.chunks.change_block(pos, new, UPDATE_ALL);
            }
            return true;
        }
        self.chunks.write_spawner(pos, |entry| {
            let mut next = match entry.get("SpawnData") {
                Some(Tag::Compound(next)) => next.clone(),
                _ => Compound::new(),
            };
            let mut entity = match next.get("entity") {
                Some(Tag::Compound(entity)) => entity.clone(),
                _ => Compound::new(),
            };
            if let Some(data) = data {
                merge(&mut entity, data);
            }
            entity.insert("id", Tag::String(kind.as_str().into()));
            next.insert("entity", Tag::Compound(entity));
            entry.insert("SpawnData", Tag::Compound(next));
        })
    }

    /// `SpawnEggItem.use`: the egg of this hand, aimed at water or lava.
    pub(super) fn use_egg(&mut self, id: i32, offhand: bool) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let Some(stack) = playing.held(offhand) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator || playing.cooling_down(&stack) {
            return;
        }
        let creative = playing.player.game_mode == GameType::Creative;
        let range = RANGE + if creative { CREATIVE_RANGE } else { 0.0 };
        let [x, y, z] = playing.player.position;
        let eye = [x, y + f64::from(playing.size().eye), z];
        let towards = view(playing.player.yaw, playing.player.pitch);
        let to = std::array::from_fn(|i| eye[i] + towards[i] * range);
        let Some(hit) = raycast::clip(&self.chunks, eye, to, true) else {
            return;
        };
        let [x, y, z] = hit.pos;
        let liquid = self
            .chunks
            .block_state(x, y, z)
            .is_some_and(|state| matches!(state.block(), Block::WATER | Block::LAVA));
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let allowed = playing.player.abilities.may_build
            && self.border.holds_block(x, z)
            && !self.protected(playing, BlockPos { x, y, z });
        if liquid && allowed && self.spawn_from_egg(&stack, hit.pos, None) {
            self.use_up(id, slot);
        }
    }
}

/// Whether `item` is one of the spawn eggs.
pub(super) fn is_egg(item: Item) -> bool {
    item.name().ends_with("_spawn_egg")
}

#[cfg(test)]
mod tests;
