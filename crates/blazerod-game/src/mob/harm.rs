//! What the world does to a creature: `Entity.baseTick` and `LivingEntity.baseTick`, what the
//! blocks it is in do, and the end of a fall. A tick only notes it, [`crate::game`] hurts.

use blazerod_data::{Block, BlockState, MobEffect};

use super::effects::is_in;
use super::{Mob, fluid_heights, surface};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Bounds, Collider};

/// The air a creature holds, and what one tick out of water gives back.
pub(crate) const MAX_AIR: i32 = 300;
const REFILL: i32 = 4;
/// The air at which it drowns once.
const DROWNS: i32 = -20;
/// How long lava and a fire block set alight.
const LAVA_IGNITES: i32 = 300;
const FIRE_IGNITES: i32 = 160;

/// One thing which the world does in a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Harm {
    /// A tick of burning.
    Burn,
    /// The eyes are in a block which suffocates.
    Wall,
    Drown,
    /// Landed on this block after falling this far.
    Fall(f64, BlockState),
    /// A fire block, with its damage.
    Fire(f32),
    /// A block which hurts what stands on it or in it: the damage type and the damage.
    Block(&'static str, f32),
    Lava,
    /// Poison, instant damage and wither which act on this tick.
    Magic(f32),
    Wither,
    /// It turns into what its species' conversion of this index says.
    Convert(usize),
    /// What its effects make of its attributes changed: the players are to be told.
    Attributes,
    /// Long enough outside the Nether.
    Zombify,
    /// A shulker left the cell named for another.
    Jumped([i32; 3]),
}

impl Mob {
    pub(crate) fn ignite(&mut self, ticks: i32) {
        if self.fire < ticks {
            self.set_fire(ticks);
        }
    }

    /// Set through this, whoever sets it. Players see it at the end of the next tick.
    pub(crate) fn set_fire(&mut self, ticks: i32) {
        // What is immune to fire never burns.
        self.fire = match self.species.fire_immune() {
            true => ticks.min(0),
            false => ticks,
        };
    }

    fn set_air(&mut self, air: i32) {
        self.air = air;
    }

    /// `isEyeInFluid(FluidTags.WATER)`.
    pub(super) fn eyes_in_water(&self, world: &impl BlockView) -> bool {
        let [x, y, z] = self.position;
        let eye = y + self.eye_height();
        let at = cell([x, eye, z]);
        let state = state_at(world, at);
        state.fluid().name().ends_with("water") && eye < surface(world, at, state)
    }

    /// Before the creature moves: burning, a wall and the air. `water` and `lava` are how high
    /// they stand.
    pub(super) fn breathe(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        (water, lava): (f64, f64),
    ) {
        if water > 0.0 {
            self.set_fire(self.fire.min(0));
            // `isSensitiveToWater`.
            if self.is_strider() || self.is_enderman() {
                self.harms.push(Harm::Block("minecraft:drown", 1.0));
            }
        }
        if self.fire > 0 {
            if self.fire % 20 == 0 && lava <= 0.0 {
                self.harms.push(Harm::Burn);
            }
            self.set_fire(self.fire - 1);
        }
        let [x, y, z] = self.position;
        let eye = y + self.eye_height();
        // `isInWall`: the box of the eyes, 0.8 of the width.
        let half = self.body.bounds().max[0] - x;
        let half = half * f64::from(0.8_f32);
        let eyes = Bounds {
            min: [x - half, eye - 5.0e-7, z - half],
            max: [x + half, eye + 5.0e-7, z + half],
        };
        if suffocates(world, collider, self, eyes) {
            self.harms.push(Harm::Wall);
        }
        let at = cell([x, eye, z]);
        let under_water =
            self.eyes_in_water(world) && state_at(world, at).block() != Block::BUBBLE_COLUMN;
        let held = |effect| self.effects.get(effect).is_some();
        // `MobEffectUtil.hasWaterBreathing` and `shouldEffectsRefillAirsupply`.
        let water = held(MobEffect::WATER_BREATHING) || held(MobEffect::CONDUIT_POWER);
        let nautilus = held(MobEffect::BREATH_OF_THE_NAUTILUS);
        // `canBreatheUnderwater`, the undead among others: a tag looked through, so asked last.
        if under_water
            && !(water || nautilus)
            && !is_in(self.species.kind, "minecraft:can_breathe_under_water")
        {
            // A file may hold any number.
            self.set_air(self.air.saturating_sub(1));
            if self.air <= DROWNS {
                self.set_air(0);
                self.harms.push(Harm::Drown);
            }
        } else if self.air < MAX_AIR && (!under_water || water || !nautilus) {
            self.set_air(self.air.saturating_add(REFILL).min(MAX_AIR));
        }
    }

    /// After it has moved, from `from`: the block stood on, then those it is in.
    pub(super) fn touch(&mut self, world: &impl BlockView, from: [f64; 3]) {
        if self.body.on_ground
            && state_at(world, self.body.on_pos(world, 0.2)).block() == Block::MAGMA_BLOCK
        {
            self.harms.push(Harm::Block("minecraft:hot_floor", 1.0));
        }
        let bounds = self.body.bounds();
        let first = cell(bounds.min.map(|c| c + 1.0e-5));
        let last = cell(bounds.max.map(|c| c - 1.0e-5));
        let mut fire: Option<f32> = None;
        let mut campfire: Option<f32> = None;
        let (mut cactus, mut berries, mut cauldron) = (false, false, false);
        for x in first[0]..=last[0] {
            for y in first[1]..=last[1] {
                for z in first[2]..=last[2] {
                    let state = state_at(world, [x, y, z]);
                    let has = |name, value| state.properties().any(|p| p == (name, value));
                    match state.block() {
                        Block::FIRE => fire = fire.or(Some(1.0)),
                        Block::SOUL_FIRE => fire = Some(2.0),
                        Block::CAMPFIRE if has("lit", "true") => campfire = campfire.or(Some(1.0)),
                        Block::SOUL_CAMPFIRE if has("lit", "true") => campfire = Some(2.0),
                        Block::CACTUS => cactus = true,
                        Block::SWEET_BERRY_BUSH => berries |= !has("age", "0"),
                        Block::LAVA_CAULDRON => cauldron = true,
                        _ => {}
                    }
                }
            }
        }
        if cactus {
            self.harms.push(Harm::Block("minecraft:cactus", 1.0));
        }
        // A grown bush pricks what moves in it.
        let walked = [0, 2]
            .iter()
            .any(|&axis| (self.position[axis] - from[axis]).abs() >= 0.003);
        if berries && walked {
            self.harms
                .push(Harm::Block("minecraft:sweet_berry_bush", 1.0));
        }
        if let Some(damage) = campfire {
            self.harms.push(Harm::Block("minecraft:campfire", damage));
        }
        if let Some(damage) = fire {
            // `BaseFireBlock.fireIgnite`.
            if self.fire < 0 {
                self.set_fire(self.fire + 1);
            }
            if self.fire >= 0 {
                self.ignite(FIRE_IGNITES);
            }
            self.harms.push(Harm::Fire(damage));
        }
        if cauldron || fluid_heights(world, &self.body)[1] > 0.0 {
            self.ignite(LAVA_IGNITES);
            self.harms.push(Harm::Lava);
        }
    }
}

fn suffocates(world: &impl BlockView, collider: &mut Collider, mob: &Mob, eyes: Bounds) -> bool {
    let mover = mob.body.mover();
    let ([x0, row, z0], [x1, _, z1]) = (cell(eyes.min), cell(eyes.max));
    (x0..=x1).any(|x| {
        (z0..=z1).any(|z| {
            if !state_at(world, [x, row, z]).suffocating() {
                return false;
            }
            // The part of the eyes in this cell.
            let within = Bounds {
                min: [
                    eyes.min[0].max(x.into()),
                    eyes.min[1],
                    eyes.min[2].max(z.into()),
                ],
                max: [
                    eyes.max[0].min(f64::from(x) + 1.0),
                    eyes.max[1],
                    eyes.max[2].min(f64::from(z) + 1.0),
                ],
            };
            collider.touches(world, mover, within)
        })
    })
}

#[cfg(test)]
mod tests;
