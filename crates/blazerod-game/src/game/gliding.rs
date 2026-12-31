//! Gliding on an elytra (`Player.tryToStartFallFlying`, `LivingEntity.updateFallFlying`,
//! `travelFallFlying`): the client flies, the server keeps the velocity it should have, wears
//! the wings and hurts whoever flies into a wall.

use blazerod_data::{Item, MobEffect, SoundEvent};
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::RandomSource;

use super::{Game, Playing};
use crate::entity_data::{FALL_FLYING, FLAGS};
use crate::inventory::{OFFHAND, Slot, Stack};

/// The `Inventory` slots where wings are worn, in the order of `EquipmentSlot`, with the name of
/// the slot of `equippable`.
const WORN: [(usize, &str); 5] = [
    (OFFHAND, "offhand"),
    (36, "feet"),
    (37, "legs"),
    (38, "chest"),
    (39, "head"),
];

/// `canGlideUsing`: a glider worn in its slot which would not break at the next damage.
fn glides(stack: &Stack, slot: &str) -> bool {
    let glider = match stack.patch("glider") {
        Some(set) => set.is_some(),
        None => stack.kind.item == Item::ELYTRA,
    };
    let breaking = stack.durability().is_some_and(|(d, max)| d >= max - 1);
    glider && stack.kind.equips.as_deref() == Some(slot) && !breaking
}

/// The unit vector of a look (`calculateViewVector`).
pub(super) fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let turn = std::f32::consts::PI / 180.0;
    let (yaw_turn, lean) = (-yaw * turn, pitch * turn);
    let level = cos(lean);
    [sin(yaw_turn) * level, -sin(lean), cos(yaw_turn) * level].map(f64::from)
}

/// The velocity of a tick of glide (`updateFallFlyingMovement`), before the movement.
pub(super) fn glide([x, y, z]: [f64; 3], yaw: f32, pitch: f32, gravity: f64) -> [f64; 3] {
    let lean = pitch * (std::f32::consts::PI / 180.0);
    let [look_x, _, look_z] = look(yaw, pitch);
    let ahead = (look_x * look_x + look_z * look_z).sqrt();
    let speed = (x * x + z * z).sqrt();
    let lift = f64::from(lean).cos().powi(2);
    let [mut x, mut y, mut z] = [x, y + gravity * (-1.0 + lift * 0.75), z];
    // A fall turns into speed ahead.
    if y < 0.0 && ahead > 0.0 {
        let gained = y * -0.1 * lift;
        x += look_x * gained / ahead;
        y += gained;
        z += look_z * gained / ahead;
    }
    // Nose up, speed turns into height.
    if lean < 0.0 && ahead > 0.0 {
        let spent = speed * f64::from(-sin(lean)) * 0.04;
        x += -look_x * spent / ahead;
        y += spent * 3.2;
        z += -look_z * spent / ahead;
    }
    if ahead > 0.0 {
        x += (look_x / ahead * speed - x) * 0.1;
        z += (look_z / ahead * speed - z) * 0.1;
    }
    let drag = f64::from(0.99_f32);
    [x * drag, y * f64::from(0.98_f32), z * drag]
}

/// What a wall does to a glider which lost `lost` of its level speed against it.
pub(super) fn crash(lost: f64) -> Option<f32> {
    let damage = (lost * 10.0 - 3.0) as f32;
    (damage > 0.0).then_some(damage)
}

impl Playing {
    pub(super) fn gliding(&self) -> bool {
        self.body.data.flag(FALL_FLYING)
    }

    /// The slots whose wings carry.
    fn wings(&self) -> Vec<usize> {
        let inventory = self.player.inventory();
        let worn = WORN.into_iter().filter(|&(slot, name)| {
            matches!(&inventory.slots[slot], Slot::Stack(stack) if glides(stack, name))
        });
        worn.map(|(slot, _)| slot).collect()
    }

    /// `canGlide`.
    fn can_glide(&self) -> bool {
        !self.player.abilities.flying
            && !self.player.on_ground
            && self.player.health > 0.0
            && self.player.effects.get(MobEffect::LEVITATION).is_none()
            // Nobody glides who rides.
            && self.riding().is_none()
            && !self.wings().is_empty()
    }

    /// The count towards wear is that of one glide.
    pub(super) fn stop_gliding(&mut self) {
        self.body.data.set_flag(FALL_FLYING, false);
        self.glide_ticks = 0;
    }

    /// The client asks to glide (`START_FALL_FLYING`).
    pub(super) fn start_gliding(&mut self) {
        let wet = self.body.wet.water || self.body.wet.lava;
        if !self.gliding() && self.can_glide() && !wet {
            self.body.data.set_flag(FALL_FLYING, true);
        } else {
            // `stopFallFlying` raises then lowers the flag: the client is told again.
            self.stop_gliding();
            self.body.data.touch(FLAGS);
        }
    }
}

impl Game {
    /// `updateFallFlying`, before the movement of the tick.
    pub(super) fn tick_gliding(&mut self) {
        let gliding = self.players.iter_mut().filter(|one| one.1.gliding());
        let gliding: Vec<i32> = gliding.map(|one| *one.0).collect();
        for id in gliding {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            // A glide which hardly loses height forgets the fall.
            if playing.body.velocity[1] > -0.5 && playing.player.fall_distance > 1.0 {
                playing.player.fall_distance = 1.0;
            }
            if !playing.can_glide() {
                playing.stop_gliding();
                continue;
            }
            playing.glide_ticks += 1;
            // Every second, one of the wings wears.
            if playing.glide_ticks % 20 == 0 {
                let wings = playing.wings();
                let drawn = self.entities.random.next_int_bounded(wings.len() as i32);
                self.damage_item(id, wings[drawn as usize], 1);
            }
        }
    }

    /// Hurts those who flew into a wall during the tick.
    pub(super) fn crash_gliders(&mut self) {
        let crashed = self.players.iter_mut();
        let crashed = crashed.filter_map(|(&id, one)| Some((id, one.crashed.take()?)));
        for (id, damage) in crashed.collect::<Vec<_>>() {
            let big = damage as i32 > 4;
            let sound = if big {
                SoundEvent::ENTITY_PLAYER_BIG_FALL
            } else {
                SoundEvent::ENTITY_PLAYER_SMALL_FALL
            };
            self.own_sound(id, sound, 1.0, 1.0);
            self.hurt(id, "minecraft:fly_into_wall", damage);
        }
    }
}

#[cfg(test)]
mod tests;
