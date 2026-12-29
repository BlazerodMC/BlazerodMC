//! The smash of a mace which hits from a fall (`MaceItem`): the damage the height adds, the
//! attacker stopped above the target, and the push of those around.

use blazerod_data::SoundEvent;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::SetEntityMotion;
use blazerod_world::save::GameType;

use super::PLAYERS_SOURCE;
use crate::game::{Game, Playing};
use crate::inventory::Stack;
use crate::mirror::lp;
use crate::player::index_of;

/// The fall from which a hit smashes, and that from which it is a heavy one.
const SMASHES_FROM: f64 = 1.5;
const HEAVY_FROM: f64 = 5.0;
/// How far from the target the others are pushed, and how hard.
const PUSH_RADIUS: f64 = 3.5;
const PUSH: f64 = 0.7_f32 as f64;
/// The velocity left to the attacker, upwards.
const HELD_UP: f64 = 0.01_f32 as f64;
/// The ticks during which the server forgives and remembers the smash.
const GRACE: u32 = 40;
/// The level event of the particles of a smash, and its data.
const PARTICLES: (i32, i32) = (2013, 750);

/// What a fall of `distance` adds to the damage: less and less for each block.
pub(super) fn smash_bonus(distance: f64) -> f32 {
    let added = if distance <= 3.0 {
        4.0 * distance
    } else if distance <= 8.0 {
        12.0 + 2.0 * (distance - 3.0)
    } else {
        22.0 + distance - 8.0
    };
    added as f32
}

impl Playing {
    /// Whether a hit with `weapon` smashes (`canSmashAttack`). There are no wings to glide with.
    pub(super) fn smashes(&self, weapon: Option<&Stack>) -> bool {
        self.player.fall_distance > SMASHES_FROM
            && weapon.is_some_and(|stack| stack.kind.item.name() == "minecraft:mace")
    }
}

impl Game {
    /// `MaceItem.hurtEnemy` and `postHurtEnemy` of a smash by `id` on `target`.
    pub(super) fn smash(&mut self, id: i32, target: i32) {
        let Some(them) = self.players.get(&target) else {
            return;
        };
        let (center, grounded) = (them.player.position, them.player.on_ground);
        let bounds = them.hit_box();
        let under = them.on_block(1.0e-5, center);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let at = playing.player.position;
        let fall = playing.player.fall_distance;
        // The first smash of a series stays the reference, unless this one is lower.
        let from = playing.damage.impulse.filter(|from| from[1] <= at[1]);
        playing.damage.impulse = Some(from.unwrap_or(at));
        playing.damage.grace = playing.damage.grace.max(GRACE);
        playing.body.velocity[1] = HELD_UP;
        let motion = SetEntityMotion {
            entity_id: VarInt(id),
            movement: lp(playing.body.velocity),
        };
        playing.send(&Clientbound::SetEntityMotion(motion));
        playing.player.fall_distance = 0.0;
        let sound = match (grounded, fall > HEAVY_FROM) {
            (false, _) => SoundEvent::ITEM_MACE_SMASH_AIR,
            (true, false) => SoundEvent::ITEM_MACE_SMASH_GROUND,
            (true, true) => SoundEvent::ITEM_MACE_SMASH_GROUND_HEAVY,
        };
        self.play_sound(None, at, sound.id().into(), PLAYERS_SOURCE, 1.0, 1.0);
        self.level_event(PARTICLES.0, under, PARTICLES.1);

        let heavy = if fall > HEAVY_FROM { 2.0 } else { 1.0 };
        for (&other, near) in &mut self.players {
            let flies = near.player.game_mode == GameType::Creative && near.player.abilities.flying;
            if other == id
                || other == target
                || near.death.buried
                || near.player.health <= 0.0
                || near.player.game_mode == GameType::Spectator
                || flies
            {
                continue;
            }
            let [x, y, z] = [0, 1, 2].map(|a| near.player.position[a] - center[a]);
            let length = (x * x + y * y + z * z).sqrt();
            let box_of = near.hit_box();
            let around = (0..3).all(|a| {
                box_of.min[a] < bounds.max[a] + PUSH_RADIUS
                    && box_of.max[a] > bounds.min[a] - PUSH_RADIUS
            });
            let resistance = near
                .player
                .value(const { index_of("minecraft:knockback_resistance") });
            let power = (PUSH_RADIUS - length) * PUSH * heavy * (1.0 - resistance);
            if !around || length > PUSH_RADIUS || power <= 0.0 {
                continue;
            }
            // As `Vec3.normalize`, which gives nothing for what is too short.
            let scale = if length < f64::from(1.0e-5_f32) {
                0.0
            } else {
                power / length
            };
            let velocity = &mut near.body.velocity;
            velocity[0] += x * scale;
            velocity[1] += PUSH;
            velocity[2] += z * scale;
            let motion = SetEntityMotion {
                entity_id: VarInt(other),
                movement: lp(*velocity),
            };
            near.body.pushed = true;
            near.send(&Clientbound::SetEntityMotion(motion));
        }
    }
}
