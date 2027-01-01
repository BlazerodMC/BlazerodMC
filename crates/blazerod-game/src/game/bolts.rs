//! What a lightning bolt does where it stands (`LightningBolt.tick`, `Entity.thunderHit`): fire on
//! normal and hard, and harm to those around.

use blazerod_data::SoundEvent;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_world::ChunkPos;
use blazerod_world::save::{Difficulty, GameType};

use super::Game;
use super::arrows::NEUTRAL_SOURCE;
use super::eating::PLAYERS_SOURCE;
use super::movement::View;
use super::weather::sees_sky;
use crate::block::has_tag;
use crate::bolt::Bolt;
use crate::collision::{BlockView, Bounds};
use crate::entities::Of;
use crate::inventory::Stack;
use crate::tool;
use blazerod_worldgen::random::RandomSource;

/// How far around its spot it strikes, and how much higher.
const REACH: f64 = 3.0;
const HIGHER: f64 = 6.0;
const DAMAGE: f32 = 5.0;
/// The ticks of fire of one whom it sets alight.
const BURNS: i32 = 160;
/// The thunder of a bolt which Channeling calls (`enchantment/channeling.json`).
const CALLED: f32 = 5.0;

impl Game {
    /// Channeling of a thrown trident which has struck a block: the bolt falls on a lightning
    /// rod under the open sky, in a thunderstorm.
    pub(super) fn channel_into_block(&mut self, trident: &Stack, cell: [i32; 3], at: [f64; 3]) {
        let [x, y, z] = cell;
        let state = View::new(&self.chunks).block_state(x, y, z);
        if !state.is_some_and(|state| has_tag(state.block(), "minecraft:lightning_rods")) {
            return;
        }
        // `BlockPos.clampLocationWithin`: the spot it struck, kept inside the block.
        let edge = f64::from(1.0e-5_f32);
        let at = std::array::from_fn(|a| {
            let low = f64::from(cell[a]);
            at[a].clamp(low + edge, low + 1.0 - edge)
        });
        self.channel(trident, cell, at, Some(NEUTRAL_SOURCE));
    }

    /// Channeling of a thrown trident which has hurt `target`.
    pub(super) fn channel_into_body(&mut self, trident: &Stack, target: i32) {
        let (at, source) = match self.players.get(&target) {
            Some(playing) => (playing.player.position, Some(PLAYERS_SOURCE)),
            None => match self.mobs().get(target) {
                // `PlaySoundEffect` sounds nothing for who is silent.
                Some(mob) => {
                    let source = mob.species.category.sound_source();
                    (mob.position, (!mob.silent()).then_some(source))
                }
                None => return,
            },
        };
        self.channel(trident, at.map(|c| c.floor() as i32), at, source);
    }

    fn channel(&mut self, trident: &Stack, cell: [i32; 3], at: [f64; 3], source: Option<i32>) {
        if !self.is_thundering() || tool::enchantment(Some(trident), "minecraft:channeling") <= 0 {
            return;
        }
        let [x, _, z] = cell;
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let chunk = self.chunks.get(chunk);
        if !chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, cell)) {
            return;
        }
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        self.add_entity(Bolt::new(self.last_entity_id, uuid, at));
        if let Some(source) = source {
            let sound = i32::from(SoundEvent::ITEM_TRIDENT_THUNDER.id());
            self.play_sound(None, at, sound, source, CALLED, 1.0);
        }
    }

    pub(super) fn strike_lightning(&mut self) {
        let bolts: Of<'_, Bolt> = self.entities.store.of();
        let ids: Vec<i32> = bolts.iter().map(|bolt| bolt.id).collect();
        let due: Vec<([f64; 3], Option<u8>, bool, bool)> = ids
            .into_iter()
            .filter_map(|id| {
                let bolt = self.entities.store.get_mut::<Bolt>(id)?;
                let strikes = std::mem::take(&mut bolt.strikes);
                let lights = bolt.lights.take();
                Some((bolt.position, lights, strikes, bolt.visual_only))
            })
            .collect();
        for (position, lights, strikes, visual_only) in due {
            if let Some(around) = lights {
                if !visual_only {
                    self.light_around(position, around);
                }
                // `powerLightningRod`, at the first flash alone: the block it stands on.
                if around > 0 {
                    let [x, y, z] = position;
                    let below = [x, y - 1.0e-6, z].map(|c| c.floor() as i32);
                    self.chunks.strike_rod(below);
                }
            }
            if strikes && !visual_only {
                self.thunder_hit(position);
            }
        }
    }

    pub(super) fn light_around(&mut self, position: [f64; 3], around: u8) {
        let at = position.map(|c| c.floor() as i32);
        let hard = matches!(self.rules.difficulty, Difficulty::Normal | Difficulty::Hard);
        // The first fires are for normal and hard alone; those of a new flash are not.
        if (around > 0 && !hard) || !self.fire_spreads_around(at) {
            return;
        }
        self.lay_fire(at);
        for _ in 0..around {
            let random = &mut self.entities.random;
            let near = at.map(|c| c + random.next_int_bounded(3) - 1);
            self.lay_fire(near);
        }
    }

    fn thunder_hit(&mut self, [x, y, z]: [f64; 3]) {
        let area = Bounds {
            min: [x - REACH, y - REACH, z - REACH],
            max: [x + REACH, y + HIGHER + REACH, z + REACH],
        };
        let touches = |bounds: Bounds| {
            (0..3).all(|a| bounds.min[a] < area.max[a] && bounds.max[a] > area.min[a])
        };
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:lightning_bolt") else {
            return;
        };
        let players: Vec<i32> = self
            .players
            .iter()
            .filter(|(_, them)| {
                them.player.game_mode != GameType::Spectator
                    && them.player.health > 0.0
                    && touches(them.bounds())
            })
            .map(|(&id, _)| id)
            .collect();
        for id in players {
            if let Some(playing) = self.players.get_mut(&id) {
                let ticks = playing.player.fire_ticks.saturating_add(1);
                playing.set_fire(ticks);
                if ticks == 0 {
                    playing.ignite(BURNS);
                }
            }
            self.damaged(id, kind, DAMAGE, None);
        }
        let mobs: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.health > 0.0 && touches(mob.body.bounds()))
            .map(|mob| mob.id)
            .collect();
        for id in mobs {
            if let Some(mob) = self.entities.store.get_mut::<crate::mob::Mob>(id) {
                let ticks = mob.fire.saturating_add(1);
                mob.set_fire(ticks);
                if ticks == 0 {
                    mob.ignite(BURNS);
                }
            }
            self.hurt_mob(id, kind, DAMAGE, None);
            if let Some(mob) = self.entities.store.get_mut::<crate::mob::Mob>(id)
                && mob.creeper()
            {
                mob.set_tag("powered", blazerod_nbt::Tag::Byte(1));
            }
        }
    }
}

#[cfg(test)]
mod tests;
