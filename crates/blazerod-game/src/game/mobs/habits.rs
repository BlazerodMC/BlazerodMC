//! What a kind of creature does besides its goals: `ambientSoundTime`, the sun on those which
//! burn in it, and how strong the difficulty makes a new one.

use blazerod_data::SoundEvent;
use blazerod_nbt::Tag;
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::entities;
use super::super::movement::View;
use super::super::weather::sees_sky;
use crate::mob::{Category, Mob};

/// `getAmbientSoundInterval`.
pub(super) const AMBIENT_INTERVAL: i32 = 80;
/// The times of the day between which monsters burn (`gameplay/monsters_burn`, the timeline of
/// the day): from dawn to dusk.
const DAWN: i64 = 23_460;
const DUSK: i64 = 12_542;
/// What `igniteForSeconds(8)` sets.
const SUN_FIRE: i32 = 160;
/// `DimensionType.MOON_BRIGHTNESS_PER_PHASE`.
const MOON: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];

/// `DifficultyInstance.getSpecialMultiplier`.
fn multiplier(effective: f32) -> f32 {
    ((effective - 2.0) / 2.0).clamp(0.0, 1.0)
}

/// `getEffectiveDifficulty`, from the difficulty (1 to 3, 0 when peaceful), the time of the day
/// clock, how long the chunk has been lived in, and the moon.
fn effective(difficulty: u8, time: i64, lived: i64, moon: f32) -> f32 {
    if difficulty == 0 {
        return 0.0;
    }
    let part = |ticks: f32, over: f32| (ticks / over).clamp(0.0, 1.0);
    let global = part(time as f32 - 72_000.0, 1_440_000.0) * 0.25;
    let local = if difficulty == 3 { 1.0 } else { 0.75 };
    let mut local = part(lived as f32, 3_600_000.0) * local;
    local += (moon * 0.25).clamp(0.0, global);
    if difficulty == 1 {
        local *= 0.5;
    }
    f32::from(difficulty) * (0.75 + global + local)
}

/// `getLightLevelDependentMagicValue` of a brightness, in the Overworld.
fn glow(brightness: u8) -> f32 {
    let light = f32::from(brightness) / 15.0;
    light / (4.0 - 3.0 * light)
}

impl Game {
    /// The multiplier of the difficulty at `position`. How long a chunk has been lived in is not
    /// counted yet: as one just made.
    pub(in crate::game) fn special_difficulty(&self, position: [f64; 3]) -> f32 {
        multiplier(self.effective_difficulty(position))
    }

    pub(super) fn effective_difficulty(&self, position: [f64; 3]) -> f32 {
        let time = self.day_time();
        let phase = time.div_euclid(24_000).rem_euclid(8);
        let moon = usize::try_from(phase).map_or(0.0, |phase| MOON[phase]);
        let loaded = self.biome_at(position.map(|c| c.floor() as i32)).is_some();
        let moon = if loaded { moon } else { 0.0 };
        effective(self.rules.difficulty as u8, time, 0, moon)
    }

    /// Before the creatures tick: who speaks, who burns in the sun, and whom the light tires.
    pub(in crate::game) fn mob_habits(&mut self) {
        let found: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.species.category == Category::Monster && !mob.dead())
            // One which does not tick would stay on fire for ever.
            .filter(|mob| {
                let chunk = [0, 2].map(|a| (mob.position[a].floor() as i32) >> 4);
                entities::ticks(&self.chunks, &self.tickets, chunk)
            })
            .map(|mob| mob.id)
            .collect();
        let time = self.day_time().rem_euclid(24_000);
        let sun = !(DUSK..DAWN).contains(&time);
        for id in found {
            let Some(mob) = self.mobs().get(id) else {
                continue;
            };
            let [x, y, z] = mob.position;
            let eyes = [x, y + mob.eye_height(), z].map(|c| c.floor() as i32);
            let glow = glow(self.brightness_now(eyes));
            let view = View::new(&self.chunks);
            let [ex, _, ez] = eyes;
            let feet = y.floor() as i32;
            let top = mob.body.bounds().max[1].floor() as i32;
            let chunk = self.chunks.get(ChunkPos {
                x: ex >> 4,
                z: ez >> 4,
            });
            let open = chunk.is_some_and(|chunk| sees_sky(chunk, eyes))
                && !mob.drenched(&view)
                && !self.is_raining_at([ex, feet, ez])
                && !self.is_raining_at([ex, top, ez]);
            let burns = mob.species.burns_in_day && sun && open && glow > 0.5;
            let burns = burns && self.entities.random.next_float() * 30.0 < (glow - 0.4) * 2.0;
            self.speak(id);
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            // `Monster.updateNoActionTime`.
            if glow > 0.5 {
                mob.tire(2);
            }
            // A helmet guards from the sun.
            let covered = matches!(
                mob.tag("equipment"),
                Some(Tag::Compound(worn)) if worn.get("head").is_some()
            );
            if burns && !covered && mob.fire < SUN_FIRE {
                mob.set_fire(SUN_FIRE);
            }
        }
    }

    /// `Mob.baseTick`: the longer it is quiet, the likelier it speaks.
    fn speak(&mut self, id: i32) {
        let random = &mut self.entities.random;
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.species.ambient.is_none() {
            return;
        }
        let draw = random.next_int_bounded(1000);
        let due = draw < mob.ambient_time;
        mob.ambient_time = mob.ambient_time.saturating_add(1);
        if !due {
            return;
        }
        mob.ambient_time = -AMBIENT_INTERVAL;
        self.say(id);
    }

    /// `playAmbientSound`: nothing from a species which has no voice of its own.
    pub(in crate::game) fn say(&mut self, id: i32) {
        let random = &mut self.entities.random;
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let Some(ambient) = mob.species.ambient else {
            return;
        };
        let (at, volume) = (mob.position, mob.species.volume);
        let source = mob.species.category.sound_source();
        let base = if mob.baby() { 1.5 } else { 1.0 };
        let pitch = (random.next_float() - random.next_float()) * 0.2 + base;
        let sound = i32::from(SoundEvent::id(ambient));
        self.creature_sound(id, at, sound, source, (volume, pitch));
    }
}

#[cfg(test)]
mod tests;
