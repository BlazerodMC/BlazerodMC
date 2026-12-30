//! What a lightning bolt does where it stands (`LightningBolt.tick`, `Entity.thunderHit`): fire on
//! normal and hard, and harm to those around.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_world::save::{Difficulty, GameType};

use super::Game;
use super::hazards::ON_FIRE;
use crate::bolt::Bolt;
use crate::collision::Bounds;
use crate::entities::Of;
use blazerod_worldgen::random::RandomSource;

/// How far around its spot it strikes, and how much higher.
const REACH: f64 = 3.0;
const HIGHER: f64 = 6.0;
const DAMAGE: f32 = 5.0;
/// The ticks of fire of one whom it sets alight.
const BURNS: i32 = 160;

impl Game {
    pub(super) fn strike_lightning(&mut self) {
        let bolts: Of<'_, Bolt> = self.entities.store.of();
        let ids: Vec<i32> = bolts.iter().map(|bolt| bolt.id).collect();
        let due: Vec<([f64; 3], Option<u8>, bool)> = ids
            .into_iter()
            .filter_map(|id| {
                let bolt = self.entities.store.get_mut::<Bolt>(id)?;
                let strikes = std::mem::take(&mut bolt.strikes);
                Some((bolt.position, bolt.lights.take(), strikes))
            })
            .collect();
        for (position, lights, strikes) in due {
            if let Some(around) = lights {
                self.light_around(position, around);
            }
            if strikes {
                self.thunder_hit(position);
            }
        }
    }

    fn light_around(&mut self, position: [f64; 3], around: u8) {
        let at = position.map(|c| c.floor() as i32);
        let hard = matches!(self.rules.difficulty, Difficulty::Normal | Difficulty::Hard);
        // The first fires are for normal and hard alone; those of a new flash are not.
        if (around > 0 && !hard) || !self.fire_spreads_around(at) {
            return;
        }
        self.set_fire(at);
        for _ in 0..around {
            let random = &mut self.entities.random;
            let near = at.map(|c| c + random.next_int_bounded(3) - 1);
            self.set_fire(near);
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
                let burning = playing.player.fire_ticks > 0;
                playing.body.data.set_flag(ON_FIRE, burning);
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
        }
    }
}

#[cfg(test)]
mod tests;
