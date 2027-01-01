//! What a creature is heard to do of its own: what it says now and then (`Mob.baseTick`), its
//! steps and its strokes in water (`Entity.move`). The draws are its own, whether it is silent
//! or not.

use blazerod_data::{Block, EntityType, SoundEvent};
use blazerod_worldgen::random::RandomSource;

use super::species::DROWNED_IN_WATER;
use super::{Mob, Voice, climbable, fluid_heights};
use crate::body::state_at;
use crate::collision::BlockView;

/// `playStepSound` of the creatures: their own, whatever they walk on.
const STEP_VOLUME: f32 = 0.15;

/// One sound of a tick, for the game to send.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Noise {
    pub(crate) at: [f64; 3],
    pub(crate) sound: SoundEvent,
    pub(crate) volume: f32,
    pub(crate) pitch: f32,
}

/// `moveDist` and `nextStep`: how far it has walked, and when the next step is heard.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stride {
    moved: f32,
    next: f32,
}

impl Default for Stride {
    fn default() -> Self {
        Self {
            moved: 0.0,
            next: 1.0,
        }
    }
}

/// `isAir`.
fn air(block: Block) -> bool {
    matches!(block, Block::AIR | Block::CAVE_AIR | Block::VOID_AIR)
}

impl Mob {
    /// What it says and does in its own voice, at the age it has.
    pub(crate) fn voice(&self) -> Option<Voice> {
        if self.species.kind == EntityType::DROWNED && self.in_water {
            return Some(DROWNED_IN_WATER);
        }
        let voice = self.species.voice(self.sound, self.baby() || self.tiny());
        // `SHULKER_HURT_CLOSED`.
        match self.is_shulker() && self.closed() {
            true => voice.map(|mut voice| {
                voice.hurt = SoundEvent::ENTITY_SHULKER_HURT_CLOSED;
                voice
            }),
            false => voice,
        }
    }

    /// `getSoundVolume`: a cube is as loud as it is large.
    pub(crate) fn volume(&self) -> f32 {
        let cubes = self.cube_size().map_or(1.0, f32::from);
        self.species.volume * cubes
    }

    /// `getVoicePitch`: higher for a young one.
    pub(crate) fn voice_pitch(&mut self) -> f32 {
        let base = if self.baby() { 1.5 } else { 1.0 };
        let random = &mut self.ai.random;
        (random.next_float() - random.next_float()) * 0.2 + base
    }

    pub(super) fn noise(&mut self, sound: SoundEvent, volume: f32, pitch: f32) {
        if !self.silent() {
            let at = self.position;
            self.noises.push(Noise {
                at,
                sound,
                volume,
                pitch,
            });
        }
    }

    /// `Mob.baseTick`: the longer it is quiet, the likelier it speaks.
    pub(crate) fn speak(&mut self) {
        let due = self.ai.random.next_int_bounded(1000) < self.ambient_time;
        self.ambient_time = self.ambient_time.saturating_add(1);
        if !due {
            return;
        }
        self.ambient_time = -self.species.category.ambient_interval();
        self.play_ambient();
    }

    /// `playAmbientSound`: nothing from a species which has no voice of its own.
    pub(crate) fn play_ambient(&mut self) {
        let Some(voice) = self.voice() else {
            return;
        };
        let pitch = self.voice_pitch();
        // A sleeper says nothing (`Villager.getAmbientSound`).
        // A shut shell is not heard (`Shulker.playAmbientSound`).
        let shut = self.is_shulker() && self.closed();
        let quiet = self.asleep.is_some() || self.is_busy() || shut;
        let mut ambient = voice.ambient.filter(|_| !quiet);
        if self.is_breeze() {
            // Quiet on the ground while it fights (`playAmbientSound`).
            if self.on_ground && self.hunt.target.is_some() {
                return;
            }
            if !self.on_ground {
                ambient = Some(SoundEvent::ENTITY_BREEZE_IDLE_AIR);
            }
        }
        if self.is_enderman() {
            if self.hunt.target.is_some() {
                ambient = Some(SoundEvent::ENTITY_ENDERMAN_SCREAM);
            }
        } else if self.neutral() && self.anger.angry {
            ambient = Some(SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_ANGRY);
        }
        if let Some(sound) = ambient {
            self.noise(sound, self.volume(), pitch);
        }
    }

    /// `applyMovementEmissionAndPlaySound`, after the movement from `from`: a step for each
    /// block or so walked, or a stroke where nothing is under the feet but water.
    pub(super) fn footfall(&mut self, world: &impl BlockView, from: [f64; 3]) {
        let [x, y, z] = [0, 1, 2].map(|a| self.position[a] - from[a]);
        let under = self.body.on_pos(world, 1.0e-5);
        let below = state_at(world, under);
        let climbs = |block| climbable(block) || block == Block::POWDER_SNOW;
        let climbed = if climbs(below.block()) { y * y } else { 0.0 };
        let length = (x * x + climbed + z * z).sqrt();
        self.stride.moved += (length * f64::from(0.6_f32)) as f32;
        if self.stride.moved <= self.stride.next || air(below.block()) {
            return;
        }
        // The block the feet are in decides what is heard; the one under them only whether a
        // step was taken.
        let effect = self.body.on_pos(world, 0.2);
        let on_ground = self.on_ground;
        let stands = |at| {
            let block = state_at(world, at).block();
            !air(block) && (on_ground || climbs(block))
        };
        let heard = stands(effect);
        let stepped = heard || stands(under);
        if heard && let Some(sound) = self.voice().and_then(|voice| voice.step) {
            // `Strider.playStepSound`: loud, and another on lava.
            let (sound, volume) = match self.is_strider() {
                true if fluid_heights(world, &self.body)[1] > 0.0 => {
                    (SoundEvent::ENTITY_STRIDER_STEP_LAVA, 1.0)
                }
                true => (sound, 1.0),
                false => (sound, STEP_VOLUME),
            };
            self.noise(sound, volume, 1.0);
        }
        let swims = !stepped && fluid_heights(world, &self.body)[0] > 0.0;
        if stepped || swims {
            // `Strider.nextStep`.
            self.stride.next = match self.is_strider() {
                true => self.stride.moved + 0.6,
                false => (self.stride.moved as i32 + 1) as f32,
            };
        }
        if swims {
            // `waterSwimSound`: louder the faster it goes.
            let flat = f64::from(0.2_f32);
            let speed = (x * x * flat + y * y + z * z * flat).sqrt() as f32 * 0.35;
            let random = &mut self.ai.random;
            let pitch = 1.0 + (random.next_float() - random.next_float()) * 0.4;
            // `getSwimSound`.
            let sound = match self.species.kind {
                EntityType::DROWNED => SoundEvent::ENTITY_DROWNED_SWIM,
                _ => self.species.category.swim_sound(),
            };
            self.noise(sound, speed.min(1.0), pitch);
        }
    }
}

#[cfg(test)]
mod tests;
