//! The experience orbs of the world: their creation, what players are told of them and their part
//! of the tick. What all entities share is in `game::entities`.

use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::Game;
use super::posture::size;
use crate::entities::Of;
use crate::experience_orb::{ExperienceOrb, Follower, shares};

/// `ExperienceOrb.DATA_VALUE`, the first field after the eight of `Entity`.
const DATA_VALUE: u8 = 8;

/// What players are told of `orb`.
pub(super) fn data(orb: &ExperienceOrb) -> Vec<(u8, EntityValue<'static>)> {
    let data = (orb.value != 0).then_some((DATA_VALUE, EntityValue::Int(orb.value)));
    data.into_iter().collect()
}

impl Game {
    /// The experience orbs, in ID order.
    #[must_use]
    pub fn orbs(&self) -> Of<'_, ExperienceOrb> {
        self.entities.store.of()
    }

    /// `ExperienceOrb.awardWithDirection`: `amount` points appear at `position` as orbs, or join
    /// orbs already there.
    pub fn award_experience(&mut self, position: [f64; 3], roughly: [f64; 3], amount: i32) {
        for value in shares(amount) {
            let entities = &mut self.entities;
            if entities
                .store
                .join_orb(position, value, &mut entities.random)
            {
                continue;
            }
            let uuid = self.random_uuid();
            self.last_entity_id += 1;
            let random = &mut self.entities.random;
            let orb =
                ExperienceOrb::thrown(self.last_entity_id, uuid, position, roughly, value, random);
            self.add_entity(orb);
        }
    }

    /// Those the orbs may follow.
    pub(super) fn followers(&self) -> Vec<Follower> {
        if self.orbs().is_empty() && self.mobs().is_empty() {
            return Vec::new();
        }
        self.players
            .iter()
            // `level.players()`, which the dead leave with their body.
            .filter(|(_, playing)| {
                playing.player.game_mode != GameType::Spectator && !playing.death.buried
            })
            .map(|(&id, playing)| Follower {
                id,
                position: playing.player.position,
                eye_height: f64::from(size(playing.body.pose).1),
                alive: playing.player.health > 0.0,
                hands: playing.player.hands(),
                crouching: playing.body.data.flag(crate::entity_data::SHIFT),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
