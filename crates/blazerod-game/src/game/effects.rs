//! The effects of the players in play: their ticks (`LivingEntity.tickEffects`), what the player
//! is told of them and what others see.

use blazerod_data::{MobEffect, ParticleType, SoundEvent};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{
    EFFECT_AMBIENT as AMBIENT_BIT, EFFECT_BLEND, EFFECT_ICON, EFFECT_VISIBLE, EntityValue,
    RemoveMobEffect, UpdateMobEffect,
};
use blazerod_protocol::play::particle::Particle;
use blazerod_world::save::GameType;

use super::{Game, Playing};
use crate::effect::{Added, Change, Effects, INFINITE, Instance};
use crate::entity_data::{
    ABSORPTION, EFFECT_AMBIENT, EFFECT_PARTICLES, GLOWING, HEALTH, INVISIBLE, Values,
};
use crate::player::Player;

const PLAYERS_SOURCE: i32 = 7;
/// The alpha of the particle of an ambient effect (`MobEffect.AMBIENT_ALPHA`).
const AMBIENT_ALPHA: u32 = 38;

fn particle(effect: MobEffect, instance: &Instance) -> Particle {
    let data = effect.data();
    let alpha = if instance.ambient { AMBIENT_ALPHA } else { 255 };
    match data.particle {
        Some(kind) => Particle::of(kind, None),
        None => Particle::of(
            ParticleType::ENTITY_EFFECT,
            Some((alpha << 24 | data.color) as i32),
        ),
    }
}

/// What `updateInvisibilityStatus` shows of `effects`: the particles of the visible ones, and
/// whether all of those are ambient.
pub(super) fn shown(effects: &Effects) -> (Vec<Particle>, bool) {
    let visible = || effects.iter().filter(|(_, i)| i.visible);
    let particles = visible().map(|(effect, instance)| particle(effect, instance));
    (particles.collect(), visible().all(|(_, i)| i.ambient))
}

/// The particles of a spectator are none. Without any effect, whether they are ambient is left as
/// it was.
pub(super) fn values(player: &Player) -> Values {
    let spectator = player.game_mode == GameType::Spectator;
    let (mut particles, ambient) = shown(&player.effects);
    if spectator {
        particles.clear();
    }
    let mut values = vec![(EFFECT_PARTICLES, EntityValue::Particles(particles))];
    if !spectator && !player.effects.is_empty() {
        values.push((EFFECT_AMBIENT, EntityValue::Boolean(ambient)));
    }
    values
}

/// The bits of the entity flags which the effects and the game mode decide, and whether each is
/// set.
pub(super) fn flags(player: &Player) -> [(u8, bool); 2] {
    let has = |effect| player.effects.get(effect).is_some();
    let spectator = player.game_mode == GameType::Spectator;
    [
        (INVISIBLE, spectator || has(MobEffect::INVISIBILITY)),
        (GLOWING, has(MobEffect::GLOWING)),
    ]
}

/// `getJumpBoostPower`: what jump boost adds to the velocity of a jump.
pub(super) fn jump_boost(player: &Player) -> f32 {
    let boost = player.effects.get(MobEffect::JUMP_BOOST);
    boost.map_or(0.0, |i| 0.1 * (f32::from(i.amplifier) + 1.0))
}

/// `getDigSpeedAmplification`: the strongest of haste and conduit power, if any.
pub(super) fn dig_speed(player: &Player) -> Option<u8> {
    let of = |effect| player.effects.get(effect).map(|i| i.amplifier);
    of(MobEffect::HASTE).max(of(MobEffect::CONDUIT_POWER))
}

/// `getModifiedSwingDuration` of an arm swing of `ticks`.
fn swing_duration(player: &Player, ticks: i32) -> i32 {
    let fatigue = player.effects.get(MobEffect::MINING_FATIGUE);
    match (dig_speed(player), fatigue) {
        (Some(haste), _) => ticks.wrapping_sub(1 + i32::from(haste)),
        // An item may say any duration: the sum of `int`s of vanilla wraps.
        (None, Some(fatigue)) => ticks.wrapping_add((1 + i32::from(fatigue.amplifier)) * 2),
        (None, None) => ticks,
    }
}

fn update(id: i32, effect: MobEffect, instance: &Instance, blend: bool) -> Clientbound<'static> {
    let bits = [
        (instance.ambient, AMBIENT_BIT),
        (instance.visible, EFFECT_VISIBLE),
        (instance.show_icon, EFFECT_ICON),
        (blend, EFFECT_BLEND),
    ];
    Clientbound::UpdateMobEffect(UpdateMobEffect {
        entity_id: VarInt(id),
        effect: VarInt(effect.id().into()),
        amplifier: VarInt(instance.amplifier.into()),
        duration: VarInt(instance.duration),
        flags: bits.iter().filter(|b| b.0).fold(0, |flags, b| flags | b.1),
    })
}

fn removal(id: i32, effect: MobEffect) -> Clientbound<'static> {
    Clientbound::RemoveMobEffect(RemoveMobEffect {
        entity_id: VarInt(id),
        effect: VarInt(effect.id().into()),
    })
}

impl Playing {
    /// The attributes after `effect` came, changed or went.
    fn refresh_attributes(&mut self, effect: MobEffect) {
        let health = self.player.health;
        self.player.refresh_modifiers(effect);
        self.body.attributes.refresh(&self.player);
        if self.player.health != health {
            let health = EntityValue::Float(self.player.health);
            self.body.data.set(HEALTH, health);
        }
    }

    /// How long the current swing keeps another from starting.
    pub(super) fn hold_swing(&mut self) {
        let length = i32::try_from(self.body.swing_length).unwrap_or(i32::MAX);
        let swing = swing_duration(&self.player, length);
        self.body.swing_hold = (swing / 2).max(0) as u32;
    }

    /// What the effects and the game mode show to others.
    pub(super) fn show_effects(&mut self) {
        self.hold_swing();
        let absorption = EntityValue::Float(self.player.absorption);
        self.body.data.set(ABSORPTION, absorption);
        for (index, value) in values(&self.player) {
            self.body.data.set(index, value);
        }
        for (flag, on) in flags(&self.player) {
            self.body.data.set_flag(flag, on);
        }
    }
}

impl Game {
    /// `addEffect`: whether something changed.
    pub fn add_effect(&mut self, id: i32, effect: MobEffect, instance: Instance) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let amplifier = instance.amplifier;
        let added = playing.player.effects.add(effect, instance);
        let new = added == Added::New;
        if added != Added::Unchanged {
            playing.refresh_attributes(effect);
            if let Some(instance) = playing.player.effects.get(effect) {
                let packet = update(id, effect, instance, new);
                playing.send(&packet);
            }
        }
        // `onEffectStarted`, even when nothing else changed.
        if effect == MobEffect::ABSORPTION {
            let player = &mut playing.player;
            let hearts = 4.0 * (f32::from(amplifier) + 1.0);
            player.absorption = player.absorption.max(hearts).min(player.max_absorption);
        }
        playing.show_effects();
        if added == Added::Unchanged {
            return false;
        }
        let sound = effect.data().sound.and_then(SoundEvent::from_name);
        if let Some(sound) = sound.filter(|_| new) {
            let at = playing.player.position;
            let sound = i32::from(sound.id());
            self.play_sound(None, at, sound, PLAYERS_SOURCE, 1.0, 1.0);
        }
        true
    }

    /// `removeEffect`: whether there was one.
    pub fn remove_effect(&mut self, id: i32, effect: MobEffect) -> bool {
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        if playing.player.effects.remove(effect).is_none() {
            return false;
        }
        playing.refresh_attributes(effect);
        playing.send(&removal(id, effect));
        playing.show_effects();
        true
    }

    /// `removeAllEffects`: whether there was any.
    pub fn clear_effects(&mut self, id: i32) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let held: Vec<MobEffect> = playing.player.effects.iter().map(|e| e.0).collect();
        for &effect in &held {
            self.remove_effect(id, effect);
        }
        !held.is_empty()
    }

    /// `sendActivePlayerEffects`, on entry.
    pub(super) fn send_effects(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let packets: Vec<_> = playing
            .player
            .effects
            .iter()
            .map(|(effect, instance)| update(id, effect, instance, false))
            .collect();
        for packet in &packets {
            playing.send(packet);
        }
    }

    /// A tick of the effects of those whose body is there, the dead included.
    pub(super) fn tick_effects(&mut self) {
        for id in self.ids() {
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let gone = playing.death.buried || playing.goes_this_tick();
            if gone || playing.player.effects.is_empty() {
                continue;
            }
            let held: Vec<MobEffect> = playing.player.effects.iter().map(|e| e.0).collect();
            for effect in held {
                self.tick_effect(id, effect);
            }
            if let Some(playing) = self.players.get_mut(&id) {
                // `aiStep`: both take the fall away, tick after tick.
                let held = &playing.player.effects;
                let slow = [MobEffect::SLOW_FALLING, MobEffect::LEVITATION];
                if slow.iter().any(|&effect| held.get(effect).is_some()) {
                    playing.player.fall_distance = 0.0;
                }
                playing.show_effects();
            }
        }
    }

    /// `tickServer`: what the effect does on this tick, then its countdown.
    fn tick_effect(&mut self, id: i32, effect: MobEffect) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(instance) = playing.player.effects.get(effect) else {
            return;
        };
        // An infinite one goes by the age of the player.
        let tick = match instance.duration {
            INFINITE => playing.ticks as i32,
            duration => duration,
        };
        if instance.lasts() && applies(effect, tick, instance.amplifier) {
            let amplifier = instance.amplifier;
            self.apply_effect(id, effect, amplifier);
        }
        // Absorption ends with its hearts, without counting down.
        let held = self.players.get(&id).map(|p| p.player.absorption);
        if effect == MobEffect::ABSORPTION && held.is_some_and(|held| held <= 0.0) {
            self.remove_effect(id, effect);
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        for change in playing.player.effects.tick_one(effect) {
            playing.refresh_attributes(effect);
            match change {
                Change::Updated(instance) => playing.send(&update(id, effect, &instance, false)),
                Change::Ended => playing.send(&removal(id, effect)),
            }
        }
    }

    /// `applyEffectTick` of the effects which [`applies`] names.
    pub(super) fn apply_effect(&mut self, id: i32, effect: MobEffect, amplifier: u8) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let player = &mut playing.player;
        // Java's shift takes the amplifier modulo 32.
        let doubled = |base: i32| base.wrapping_shl(amplifier.into());
        let level = i32::from(amplifier) + 1;
        match effect {
            MobEffect::REGENERATION if player.health < player.max_health => player.heal(1.0),
            MobEffect::INSTANT_HEALTH => player.heal(doubled(4).max(0) as f32),
            MobEffect::HUNGER => player.exhaust(0.005 * level as f32),
            // `FoodData.eat` with a saturation modifier of 1.
            MobEffect::SATURATION => player.eat(level, level as f32 * 2.0),
            // Poison does not kill.
            MobEffect::POISON if player.health > 1.0 => {
                self.hurt(id, "minecraft:magic", 1.0);
                return;
            }
            MobEffect::WITHER => {
                self.hurt(id, "minecraft:wither", 1.0);
                return;
            }
            MobEffect::INSTANT_DAMAGE => {
                self.hurt(id, "minecraft:magic", doubled(6) as f32);
                return;
            }
            _ => {}
        }
        let health = EntityValue::Float(player.health);
        playing.body.data.set(HEALTH, health);
    }
}

/// `shouldApplyEffectTickThisTick`, for what is done to a living entity: `tick` is the duration
/// left, or its age.
pub(crate) fn applies(effect: MobEffect, tick: i32, amplifier: u8) -> bool {
    let every = |interval: i32| {
        let interval = interval.wrapping_shr(amplifier.into());
        interval == 0 || tick % interval == 0
    };
    match effect {
        MobEffect::INSTANT_HEALTH | MobEffect::INSTANT_DAMAGE | MobEffect::SATURATION => tick >= 1,
        MobEffect::HUNGER => true,
        MobEffect::REGENERATION => every(50),
        MobEffect::POISON => every(25),
        MobEffect::WITHER => every(40),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
