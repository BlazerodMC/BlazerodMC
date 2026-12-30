//! A player using something on a creature (`handleInteract`), and what a young one which was fed
//! shows.

use blazerod_data::ParticleType;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{EntityEvent, LevelParticles};
use blazerod_protocol::play::particle::{Particle, ParticleData};
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::inventory::{Slot, item_tagged};
use crate::mob::Mob;
use crate::mob::love::Fed;
use blazerod_worldgen::random::RandomSource;

/// `IN_LOVE_HEARTS`.
const HEARTS: i8 = 18;
/// What `handleInteract` allows beyond the reach of the player.
const BEYOND: f64 = 3.0;

impl Game {
    /// `interact`: `target` is what the client says, which may be anything. Only food given to a
    /// creature does something yet.
    pub(in crate::game) fn interact_packet(&mut self, id: i32, target: i32, offhand: bool) {
        if self.expelled.iter().any(|&(who, _)| who == id) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.watch.heard = true;
        if playing.predictions.broken || !playing.client_loaded() {
            return;
        }
        playing.acted();
        let Some(mob) = self.entities.store.get::<Mob>(target) else {
            return;
        };
        let at = mob.position.map(|c| c.floor() as i32);
        let (bounds, food, dead) = (mob.body.bounds(), mob.species.food, mob.dead());
        if dead || !self.border.holds_block(at[0], at[2]) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator
            || !playing.reaches_to_use(&bounds, BEYOND)
        {
            return;
        }
        let slot = playing.hand_slot(offhand);
        let Some(stack) = playing.held(offhand) else {
            return;
        };
        if playing.cooling_down(&stack) || !item_tagged(stack.kind.item, food) {
            return;
        }
        let (by, keeps) = (playing.uuid, playing.player.abilities.instabuild);
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        let Some(fed) = mob.feed(by) else {
            return;
        };
        if !keeps && let Some(playing) = self.players.get_mut(&id) {
            let held = &mut playing.player.inventory_mut().slots[slot];
            match held {
                Slot::Stack(stack) if stack.count > 1 => stack.count -= 1,
                _ => *held = Slot::Empty,
            }
            playing.send_slots(&[slot]);
        }
        match fed {
            Fed::InLove => {
                let event = EntityEvent {
                    entity_id: target,
                    event: HEARTS,
                };
                self.send_to_viewers(target, &Clientbound::EntityEvent(event));
                self.sound_eating(target);
                // The client leaves the swing to the server.
                self.swing_arm_of_all(id, offhand);
            }
            Fed::Grew => {
                self.sound_eating(target);
                self.swing_arm(id, offhand);
            }
        }
    }

    /// `playEatingSound`, in the voice and at the pitch of the one fed: all hear it.
    fn sound_eating(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let Some(sound) = mob.species.eat_sound(mob.sound, mob.baby()) else {
            return;
        };
        let silent = mob.tag("Silent").and_then(blazerod_nbt::Tag::as_int);
        if silent.is_some_and(|value| value != 0) {
            return;
        }
        let base = if mob.baby() { 1.5 } else { 1.0 };
        let random = &mut mob.ai.random;
        let pitch = (random.next_float() - random.next_float()) * 0.2 + base;
        let (at, volume) = (mob.position, mob.species.volume);
        let source = mob.species.category.sound_source();
        self.play_sound(None, at, i32::from(sound.id()), source, volume, pitch);
    }

    /// The happy particles of the young ones which were fed (`AgeableMob.aiStep`).
    pub(in crate::game) fn show_growth(&mut self) {
        let growing: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.shows_growth)
            .map(|mob| mob.id)
            .collect();
        let Some(kind) = ParticleType::REGISTRY.id("minecraft:happy_villager") else {
            return;
        };
        for id in growing {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            // Shown once, also where the creature does not tick again for a while.
            mob.shows_growth = false;
            let [x, y, z] = mob.somewhere();
            let packet = Clientbound::LevelParticles(LevelParticles {
                particle: Particle {
                    kind: i32::from(kind),
                    data: ParticleData::None,
                },
                override_limiter: false,
                always_show: false,
                x,
                y,
                z,
                x_dist: 0.0,
                y_dist: 0.0,
                z_dist: 0.0,
                x_speed: 0.0,
                y_speed: 0.0,
                z_speed: 0.0,
                count: VarInt(1),
                randomization: VarInt(0),
            });
            let players = self.players.keys().copied().collect();
            self.show_particles(&packet, [x, y, z], false, players);
        }
    }
}

#[cfg(test)]
mod tests;
