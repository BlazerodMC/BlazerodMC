//! The experience orbs of the world: their creation, what players are told of them and their part
//! of the tick. What all entities share is in `game::entities`.

use blazerod_data::MobEffect;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::{Game, SHIFT};
use crate::entities::Of;
use crate::experience_orb::{ExperienceOrb, Follower, shares};
use crate::inventory::Slot;
use blazerod_world::save::Difficulty;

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
        let peaceful = self.rules.difficulty == Difficulty::Peaceful;
        self.players
            .iter()
            // `level.players()`, which the dead leave with their body.
            .filter(|(_, playing)| {
                playing.player.game_mode != GameType::Spectator && !playing.death.buried
            })
            .map(|(&id, playing)| {
                let player = &playing.player;
                let size = playing.size();
                let alive = player.health > 0.0;
                let spared = player.invulnerable || player.abilities.invulnerable;
                let sneaks = playing.body.data.flag(SHIFT);
                let mut visibility = if sneaks { 0.8 } else { 1.0 };
                if player.effects.get(MobEffect::INVISIBILITY).is_some() {
                    // The share of the four pieces of armor which are worn.
                    let slots = &player.inventory().slots;
                    let worn = (2..6).filter(|&index| {
                        let slot = slots.get(player.equipment_slot(index));
                        !matches!(slot, None | Some(Slot::Empty))
                    });
                    let cover = (worn.count() as f64 / 4.0).max(0.1);
                    visibility *= 0.7 * cover;
                }
                let slots = &player.inventory().slots;
                let gilded = (2..6).any(|index| {
                    matches!(slots.get(player.equipment_slot(index)), Some(Slot::Stack(stack))
                        if crate::inventory::item_tagged(stack.kind.item, "minecraft:piglin_safe_armor"))
                });
                Follower {
                    gilded,
                    uuid: playing.uuid,
                    id,
                    position: player.position,
                    eye_height: f64::from(size.eye),
                    yaw: player.yaw,
                    height: f64::from(size.height),
                    width: f64::from(size.width),
                    alive,
                    attackable: alive && !spared && !peaceful,
                    visibility,
                    hands: player.hands(),
                    crouching: sneaks,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
