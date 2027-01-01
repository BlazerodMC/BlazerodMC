//! The wind charge (`WindChargeItem`, `WindCharge`): thrown by hand, it hurts what it flies into,
//! and bursts where it stops, which throws what is around without breaking anything.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, ParticleType, SoundEvent};
use blazerod_protocol::List;
use blazerod_protocol::play::clientbound::{Explode, SoundHolder};
use blazerod_protocol::play::particle::Particle;
use blazerod_protocol::play::{Clientbound, Vec3};
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::commands::kill::mob_name;
use super::damage::{Placed, Through};
use super::explosion::{Source, shuffle};
use super::place::BLOCKS_SOURCE;
use super::thrown::NEUTRAL_SOURCE;
use crate::arrow::{along_look, spread};
use crate::block::{self, redstone::OTHER_ON_TARGET};
use crate::collision::BlockView;
use crate::inventory::Slot;
use crate::thrown::Struck;
use crate::wind_charge::WindCharge;

/// `WindChargeItem.PROJECTILE_SHOOT_POWER`.
const POWER: f32 = 1.5;
/// The radius of its burst.
const RADIUS: f32 = 1.2;
/// That of a breeze's charge.
const BREEZE_RADIUS: f32 = 3.0;
/// How far off a face it met it bursts, along each axis.
const OFF_FACE: f64 = 0.25;
/// The spread of each part of the way of a charge which is not thrown.
const SPREAD: f64 = 0.114_850_000_000_000_01;
/// The pitch of the sound of one which is not thrown, drawn between the two.
const DISPENSED_PITCH: [f32; 2] = [0.333_333_34, 0.5];
/// How far over the top of the world one goes before it bursts.
const CEILING: i32 = 30;

impl Game {
    /// The charge of `slot`, thrown (`WindChargeItem.use`): it starts at the height of the eyes.
    pub(super) fn throw_wind_charge(&mut self, id: i32, slot: usize) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let owner = playing.uuid;
        let Slot::Stack(stack) = &playing.player.inventory().slots[slot] else {
            return;
        };
        let stack = stack.clone();
        if !playing.player.abilities.instabuild {
            if !playing.player.inventory_mut().take_one(slot) {
                playing.body.equipment.refresh();
                return;
            }
            playing.send_slots(&[slot]);
        }
        playing.start_cooldown(&stack);
        let player = &playing.player;
        let at @ [x, y, z] = player.position;
        let aim = along_look([player.yaw, player.pitch]);
        let eyes = y + f64::from(playing.size().eye);
        let moved = playing.known_movement;
        let lift = if player.on_ground { 0.0 } else { moved[1] };
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut charge = WindCharge::new(self.last_entity_id, uuid, [x, eyes, z]);
        let mut velocity = spread(aim, POWER, 1.0, &mut self.entities.random);
        for (velocity, moved) in velocity.iter_mut().zip([moved[0], lift, moved[2]]) {
            *velocity += moved;
        }
        charge.launch(velocity);
        (charge.owner, charge.owner_id) = (Some(owner), id);
        self.add_entity(charge);
        let pitch = 0.4 / (self.entities.random.next_float() * 0.4 + 0.8);
        let sound = i32::from(SoundEvent::ENTITY_WIND_CHARGE_THROW.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, 0.5, pitch);
    }

    /// Bursts the charges which met something in this tick, or left the world by its top.
    pub(super) fn burst_wind_charges(&mut self) {
        if self.entities.store.of::<WindCharge>().is_empty() {
            return;
        }
        let mut due = Vec::new();
        for charge in self.entities.store.of::<WindCharge>().iter() {
            let cell = charge.position.map(|c| c.floor() as i32);
            let heights = self.chunks.heights(cell);
            let gone = heights.is_some_and(|h| cell[1] > h.end() + CEILING);
            if charge.struck.is_some() || gone {
                due.push((
                    charge.id,
                    charge.struck,
                    charge.position,
                    charge.velocity,
                    charge.owner,
                    (charge.breeze, charge.owner_id),
                ));
            }
        }
        for (id, struck, position, velocity, owner, (breeze, owner_id)) in due {
            let mut center = position;
            match struck {
                Some(Struck::Block(cell, face)) => {
                    self.chunks
                        .hit_target(cell, position, face, OTHER_ON_TARGET);
                    self.chunks.projectile_hit_bell(cell, position, face);
                    self.chunks.projectile_hit_leaf(cell);
                    let away = face.from([0; 3]);
                    center = std::array::from_fn(|a| center[a] + f64::from(away[a]) * OFF_FACE);
                }
                Some(Struck::Entity(target)) => {
                    let from = breeze.then_some(owner_id);
                    self.hit_by_wind_charge(id, target, position, velocity, owner, from);
                }
                None => {}
            }
            self.remove_entities(&[id]);
            self.burst_of(center, breeze);
        }
    }

    /// `AbstractWindCharge.onHitEntity`: 1 of damage.
    fn hit_by_wind_charge(
        &mut self,
        id: i32,
        target: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        owner: Option<u128>,
        breeze: Option<i32>,
    ) {
        let attacker = owner.and_then(|owner| {
            let mut players = self.players.iter();
            players
                .find(|(_, one)| one.uuid == owner)
                .map(|(&id, _)| id)
        });
        let Some(kind) = DAMAGE_TYPE.registry.id("minecraft:wind_charge") else {
            return;
        };
        let kind_of_charge = match breeze {
            Some(_) => EntityType::BREEZE_WIND_CHARGE,
            None => EntityType::WIND_CHARGE,
        };
        // The breeze which shot it is who is told of.
        let cause = breeze.and_then(|by| self.mobs().get(by));
        let placed = Placed {
            cause: cause.map(|mob| (mob.id, mob_name(mob))),
            ..Placed::default()
        };
        if self.players.contains_key(&target) {
            let name = kind_of_charge.name();
            let name = name.replace("minecraft:", "entity.minecraft.");
            let through = Through {
                id,
                position,
                velocity,
                name: Text::translatable(name),
                knocks: false,
                pierces: false,
            };
            self.damaged_from(target, kind, 1.0, attacker, Some(through), placed);
        } else {
            let direct = Some((id, velocity));
            self.hurt_mob_from(target, kind, 1.0, attacker, direct, &placed);
        }
    }

    /// The burst of a wind charge around `center`: no block goes, nothing is hurt, what is
    /// there is thrown.
    #[cfg(test)]
    pub(super) fn wind_burst(&mut self, center: [f64; 3]) {
        self.burst_of(center, false);
    }

    /// [`Self::wind_burst`], or that of a breeze's charge: wider, pushing no more than a blast,
    /// and leaving the blocks alone without `mob_griefing`.
    fn burst_of(&mut self, center: [f64; 3], breeze: bool) {
        let (radius, particle, burst) = match breeze {
            true => (
                BREEZE_RADIUS,
                // The small one where no block is worked.
                match self.game_rules.values.mob_griefing {
                    true => ParticleType::GUST_EMITTER_LARGE,
                    false => ParticleType::GUST_EMITTER_SMALL,
                },
                SoundEvent::ENTITY_BREEZE_WIND_BURST,
            ),
            false => (
                RADIUS,
                ParticleType::GUST_EMITTER_SMALL,
                SoundEvent::ENTITY_WIND_CHARGE_WIND_BURST,
            ),
        };
        let mut cells = self.wind_reaches(center, radius);
        let count = cells.len();
        let source = Source {
            wind: true,
            breeze,
            ..Source::default()
        };
        self.hurt_entities(center, radius, false, &source);
        shuffle(&mut cells, &mut self.loot.level);
        if !breeze || self.game_rules.values.mob_griefing {
            for cell in cells {
                self.burst_on(cell);
            }
        }
        let [x, y, z] = center;
        let sound = i32::from(burst.id());
        let packet = Clientbound::Explode(Explode {
            center: Vec3 { x, y, z },
            radius,
            block_count: i32::try_from(count).unwrap_or(i32::MAX),
            particle: Some(Particle::of(particle, None)),
            sound: Some(SoundHolder::Registered(sound)),
            block_particles: List(Vec::new()),
        });
        self.tell_near(center, &packet);
    }

    /// What the burst does to the block of `cell`: it opens, presses, rings or puts out.
    fn burst_on(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        if state.block() == Block::BELL {
            self.chunks.ring_bell(pos, None);
            return;
        }
        let Some(used) = block::burst(state) else {
            return;
        };
        self.chunks.write_used(pos, &used);
        self.wet_trapdoor(pos, used.state);
        let pitch = used
            .pitch
            .unwrap_or_else(|| self.entities.random.next_float() * 0.1 + 0.9);
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, used.sound, BLOCKS_SOURCE, used.volume, pitch);
    }

    /// A charge which a dispenser or an ominous item spawner lets go at `at` towards `step`
    /// (`WindChargeItem.asProjectile`): no speed is added to the one drawn here.
    pub(super) fn blow_off(&mut self, at: [f64; 3], step: [f64; 3]) {
        let random = &mut self.entities.random;
        let velocity = step.map(|way| random.triangle(way, SPREAD));
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut charge = WindCharge::new(self.last_entity_id, uuid, at);
        charge.launch(velocity);
        self.add_entity(charge);
    }

    /// The sound of a charge which leaves with nobody to throw it, at `at`.
    pub(super) fn blown_off_sound(&mut self, at: [f64; 3], source: i32) {
        let [low, high] = DISPENSED_PITCH;
        let pitch = low + self.entities.random.next_float() * (high - low);
        let sound = i32::from(SoundEvent::ENTITY_WIND_CHARGE_THROW.id());
        self.play_sound(None, at, sound, source, 0.5, pitch);
    }
}

#[cfg(test)]
mod tests;
