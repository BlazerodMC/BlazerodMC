//! What a kind of creature does besides its goals: the sun on those which burn in it, and how strong the difficulty makes a new one.

use blazerod_nbt::Tag;
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::entities;
use super::super::movement::View;
use super::super::weather::sees_sky;
use crate::mob::harm::Harm;
use crate::mob::{Category, Mob};

/// The times of the day between which monsters burn (`gameplay/monsters_burn`, the timeline of
/// the day): from dawn to dusk.
const DAWN: i64 = 23_460;
const DUSK: i64 = 12_542;
/// What `igniteForSeconds(8)` sets.
const SUN_FIRE: i32 = 160;
/// `DimensionType.MOON_BRIGHTNESS_PER_PHASE`.
pub(in crate::game) const MOON: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];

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
    /// The multiplier of the difficulty at `position`.
    pub(in crate::game) fn special_difficulty(&self, position: [f64; 3]) -> f32 {
        multiplier(self.effective_difficulty(position))
    }

    pub(in crate::game) fn effective_difficulty(&self, position: [f64; 3]) -> f32 {
        let time = self.day_time();
        let phase = time.div_euclid(24_000).rem_euclid(8);
        let moon = usize::try_from(phase).map_or(0.0, |phase| MOON[phase]);
        // Neither the moon nor time lived in where no chunk is (`getCurrentDifficultyAt`).
        let [x, _, z] = position.map(|c| (c.floor() as i32) >> 4);
        let chunk = self.chunks.get(ChunkPos { x, z });
        let (lived, moon) = chunk.map_or((0, 0.0), |chunk| (chunk.inhabited_time(), moon));
        effective(self.rules.difficulty as u8, time, lived, moon)
    }

    /// The monsters which act this tick: one which does not tick would stay as it is for ever.
    fn monsters(&self) -> Vec<i32> {
        self.mobs()
            .iter()
            .filter(|mob| mob.species.category == Category::Monster && !mob.dead())
            .filter(|mob| {
                let chunk = [0, 2].map(|a| (mob.position[a].floor() as i32) >> 4);
                entities::ticks(&self.chunks, &self.tickets, chunk)
            })
            .map(|mob| mob.id)
            .collect()
    }

    /// The brightness at the eyes of a creature, as a part of one, and the cell of its eyes.
    fn light_of(&self, mob: &Mob) -> (f32, [i32; 3]) {
        let [x, y, z] = mob.position;
        let eyes = [x, y + mob.eye_height(), z].map(|c| c.floor() as i32);
        (glow(self.brightness_now(eyes)), eyes)
    }

    /// Whether the sun is up (`isBrightOutside`).
    pub(super) fn is_day(&self) -> bool {
        !(DUSK..DAWN).contains(&self.day_time().rem_euclid(24_000))
    }

    /// How bright it is at the eyes of the creature, and whether the sky is over them.
    pub(super) fn sunlight_on(&self, mob: &Mob) -> (f32, bool) {
        let (glow, eyes) = self.light_of(mob);
        let chunk = self.chunks.get(ChunkPos {
            x: eyes[0] >> 4,
            z: eyes[2] >> 4,
        });
        let open = chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, eyes));
        (glow, open)
    }

    /// `Blaze.aiStep`: rain on its feet or its head hurts it as water does.
    pub(in crate::game) fn rain_on_blazes(&mut self) {
        if !self.is_raining() {
            return;
        }
        let wet: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.is_blaze() && !mob.dead())
            .filter(|mob| {
                let [x, y, z] = mob.position.map(|c| c.floor() as i32);
                let head = mob.position[1] + f64::from(mob.dimensions()[1]);
                self.is_raining_at([x, y, z]) || self.is_raining_at([x, head.floor() as i32, z])
            })
            .map(|mob| mob.id)
            .collect();
        for id in wet {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.harms.push(Harm::Block("minecraft:drown", 1.0));
            }
        }
    }

    /// Before the creatures tick: the light tires monsters (`Monster.updateNoActionTime`).
    pub(in crate::game) fn tire_monsters(&mut self) {
        for id in self.monsters() {
            let lit = self
                .mobs()
                .get(id)
                // A magma cube and a blaze count as lit wherever they are.
                .is_some_and(|mob| mob.magma() || mob.is_blaze() || self.light_of(mob).0 > 0.5);
            if lit && let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.tire(2);
            }
        }
    }

    /// After the creatures tick, as `aiStep` follows `baseTick`: who burns in the sun.
    pub(in crate::game) fn burn_monsters(&mut self) {
        let found = self.monsters();
        let sun = self.is_day();
        for id in found {
            let Some(mob) = self.mobs().get(id) else {
                continue;
            };
            let y = mob.position[1];
            let (glow, eyes) = self.light_of(mob);
            let view = View::new(&self.chunks);
            let [ex, _, ez] = eyes;
            let feet = y.floor() as i32;
            let top = mob.body.bounds().max[1].floor() as i32;
            let chunk = self.chunks.get(ChunkPos {
                x: ex >> 4,
                z: ez >> 4,
            });
            let open = chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, eyes))
                && !mob.drenched(&view)
                && !self.is_raining_at([ex, feet, ez])
                && !self.is_raining_at([ex, top, ez]);
            let burns = mob.species.burns_in_day && sun && open && glow > 0.5;
            let burns = burns && self.entities.random.next_float() * 30.0 < (glow - 0.4) * 2.0;
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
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

    /// Sends what the creatures were heard to do in their tick.
    pub(in crate::game) fn sound_mobs(&mut self) {
        let loud: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| !mob.noises.is_empty())
            .map(|mob| mob.id)
            .collect();
        for id in loud {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let source = mob.species.category.sound_source();
            let mut noises = std::mem::take(&mut mob.noises);
            for one in noises.drain(..) {
                let sound = i32::from(one.sound.id());
                self.play_sound(None, one.at, sound, source, one.volume, one.pitch);
            }
            // Kept, so that the next sound finds its room.
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.noises = noises;
            }
        }
    }
}

#[cfg(test)]
mod tests;
