//! What a breeze does to the world: the wind charges it shoots, and what it turns back.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::posture::size;
use crate::arrow::spread;
use crate::game::Difficulty;
use crate::mob::Mob;
use crate::wind_charge::WindCharge;

/// The speed of its charges.
const POWER: f32 = 0.7;

impl Game {
    /// A wind charge of the breeze `id` at the player `player`, less true the easier the game.
    pub(in crate::game) fn breeze_shot(&mut self, id: i32, player: i32) {
        let difficulty = match self.rules.difficulty {
            Difficulty::Peaceful => 0,
            Difficulty::Easy => 1,
            Difficulty::Normal => 2,
            Difficulty::Hard => 3,
        };
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        let [x, y, z] = playing.player.position;
        let height = size(playing.body.pose, playing.player.scale).height;
        let aim_at = [x, y + f64::from(height) * 0.3, z];
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (from, owner) = (firing_spot(mob), mob.uuid);
        let aim = [0, 1, 2].map(|i| aim_at[i] - from[i]);
        let uncertainty = (5 - difficulty * 4) as f32;
        let velocity = spread(aim, POWER, uncertainty, &mut self.entities.random);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut charge = WindCharge::new(self.last_entity_id, uuid, from);
        charge.breeze = true;
        charge.launch(velocity);
        (charge.owner, charge.owner_id) = (Some(owner), id);
        self.add_entity(charge);
    }

    /// `deflects_projectiles`: whether what flies into `target` is sent back, with its sound.
    pub(in crate::game) fn deflects(&mut self, target: i32) -> bool {
        let Some(mob) = self.mobs().get(target) else {
            return false;
        };
        if mob.species.kind != EntityType::BREEZE {
            return false;
        }
        let (at, source) = (mob.position, mob.species.category.sound_source());
        let sound = i32::from(SoundEvent::ENTITY_BREEZE_DEFLECT.id());
        self.creature_sound(target, at, sound, source, (1.0, 1.0));
        true
    }
}

/// Where its charges leave from (`getFiringYPosition`).
fn firing_spot(mob: &Mob) -> [f64; 3] {
    let [x, y, z] = mob.position;
    let height = f64::from(mob.dimensions()[1]);
    [x, y + height / 2.0 + f64::from(0.3_f32), z]
}

#[cfg(test)]
mod tests;
