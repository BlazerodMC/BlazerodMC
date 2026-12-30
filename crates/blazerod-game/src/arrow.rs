//! An arrow (`world/entity/projectile/arrow/AbstractArrow`): its flight, what stops it in a
//! block and what makes it fall again.
//!
//! Not handled: what it hits other than blocks, the push of flowing water, what blocks do when an
//! arrow strikes them, the world border.

use std::ops::{Deref, DerefMut};

use blazerod_data::{BlockState, EntityType, Fluid, Item};
use blazerod_nbt::Compound;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Bounds, Collider, offset};
use crate::inventory::Stack;
use crate::raycast::clip_collider;

/// `sized(0.5F, 0.5F)`.
const SIZE: f64 = 0.5;
const GRAVITY: f64 = 0.05;
const AIR_INERTIA: f32 = 0.99;
const WATER_INERTIA: f32 = 0.6;
/// Ticks in a block before it is gone.
pub const LIFETIME: i32 = 1200;
/// `shakeTime` of an arrow which has just struck.
const SHAKE: i32 = 7;
/// What it starts with (`ARROW_BASE_DAMAGE`).
pub const BASE_DAMAGE: f64 = 2.0;
/// No shot goes this fast; a ray stays short whatever its owner was doing.
const FASTEST: f64 = 100.0;

/// Who may take it from the ground (`AbstractArrow.Pickup`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pickup {
    #[default]
    Disallowed,
    Allowed,
    CreativeOnly,
}

#[derive(Debug, Clone)]
pub struct Arrow {
    pub id: i32,
    pub uuid: u128,
    /// `arrow` or `spectral_arrow`.
    pub kind: EntityType,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub life: i32,
    /// `shake`: it cannot be picked up while it lasts.
    pub shake: i32,
    pub in_ground: bool,
    /// `lastState`: the block it struck.
    pub(crate) struck: Option<BlockState>,
    pub pickup: Pickup,
    pub base_damage: f64,
    pub critical: bool,
    /// What it gives back to who picks it up.
    pub stack: Stack,
    /// The bow it was shot from.
    pub weapon: Option<Stack>,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    /// Ticks lived (`tickCount`).
    pub(crate) ticks: u32,
    in_water: bool,
    /// The pitch of the sound of the strike, until it is played.
    pub(crate) thud: Option<f32>,
    /// To be announced without waiting for the interval (`needsSync`).
    pub(crate) needs_sync: bool,
    /// Its data have changed since the trackers last read them.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Arrow {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Arrow {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The type of the entity which the item `item` shoots.
pub(crate) fn kind_of(item: Item) -> EntityType {
    match item == Item::SPECTRAL_ARROW {
        true => EntityType::SPECTRAL_ARROW,
        false => EntityType::ARROW,
    }
}

/// `BowItem.getPowerForTime`: how hard a bow drawn for `ticks` shoots, up to 1.
pub(crate) fn power(ticks: i32) -> f32 {
    let drawn = ticks as f32 / 20.0;
    ((drawn * drawn + drawn * 2.0) / 3.0).min(1.0)
}

/// `Mth.atan2` of a velocity, in degrees: its yaw and its pitch.
fn facing([x, y, z]: [f64; 3]) -> [f32; 2] {
    let degrees = |y, x| (mth::atan2(y, x) * 180.0 / f64::from(std::f32::consts::PI)) as f32;
    [degrees(x, z), degrees(y, (x * x + z * z).sqrt())]
}

/// `Projectile.lerpRotation`: a fifth of the short way from `old` to `new`.
pub(crate) fn lerp_rotation(mut old: f32, new: f32) -> f32 {
    // An angle out of an entity file may be any number of turns away.
    if old.abs() > 360.0 {
        old %= 360.0;
    }
    while new - old < -180.0 {
        old -= 360.0;
    }
    while new - old >= 180.0 {
        old += 360.0;
    }
    old + 0.2 * (new - old)
}

impl Arrow {
    /// An arrow at `position`, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], stack: Stack) -> Self {
        Self {
            id,
            uuid,
            kind: kind_of(stack.kind.item),
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            life: 0,
            shake: 0,
            in_ground: false,
            struck: None,
            pickup: Pickup::Disallowed,
            base_damage: BASE_DAMAGE,
            critical: false,
            stack,
            weapon: None,
            owner: None,
            owner_id: 0,
            ticks: 0,
            in_water: false,
            thud: None,
            needs_sync: false,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    /// `Projectile.shootFromRotation`: towards where the shooter looks, at `speed`, spread by
    /// `uncertainty`, plus the movement of the shooter, the height of it only in the air.
    pub(crate) fn shoot(
        &mut self,
        [yaw, pitch]: [f32; 2],
        speed: f32,
        uncertainty: f32,
        (moved, on_ground): ([f64; 3], bool),
        random: &mut LegacyRandom,
    ) {
        let radians = |degrees: f32| degrees * (std::f32::consts::PI / 180.0);
        let (yaw, pitch) = (radians(yaw), radians(pitch));
        let aim = [
            -mth::sin(yaw) * mth::cos(pitch),
            -mth::sin(pitch),
            mth::cos(yaw) * mth::cos(pitch),
        ]
        .map(f64::from);
        let length = aim.iter().map(|c| c * c).sum::<f64>().sqrt();
        let spread = 0.017_227_5 * f64::from(uncertainty);
        let velocity = aim.map(|c| {
            let towards = if length < 1.0e-5 { 0.0 } else { c / length };
            let off = spread * (random.next_double() - random.next_double());
            (towards + off) * f64::from(speed)
        });
        [self.yaw, self.pitch] = facing(velocity);
        let inherited = [moved[0], if on_ground { 0.0 } else { moved[1] }, moved[2]];
        self.velocity =
            std::array::from_fn(|a| (velocity[a] + inherited[a]).clamp(-FASTEST, FASTEST));
        self.needs_sync = true;
        self.life = 0;
    }

    fn set_in_ground(&mut self, in_ground: bool) {
        if self.in_ground != in_ground {
            self.in_ground = in_ground;
            self.dirty = true;
        }
    }

    fn set_critical(&mut self, critical: bool) {
        if self.critical != critical {
            self.critical = critical;
            self.dirty = true;
        }
    }

    /// Whether the point it is at lies in a box of the block there.
    fn inside_block(&self, world: &impl BlockView) -> bool {
        let at @ [x, y, z] = cell(self.position);
        let state = state_at(world, at);
        let by = offset(state, x, z);
        let origin = [x, y, z].map(f64::from);
        state.collision_shape().iter().any(|shape| {
            (0..3).all(|a| {
                let from = origin[a] + by[a];
                from + shape[a] <= self.position[a] && self.position[a] < from + shape[a + 3]
            })
        })
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
    ) {
        let first = self.ticks == 0;
        self.ticks = self.ticks.wrapping_add(1);
        let movement = self.velocity;
        let state = state_at(world, cell(self.position));
        if self.inside_block(world) {
            self.velocity = [0.0; 3];
            if !self.in_ground && !first && self.shake <= 0 {
                self.shake = SHAKE;
            }
            self.set_in_ground(true);
        }
        self.shake = (self.shake - 1).max(0);
        if self.in_ground {
            // `shouldFall`: nothing is left around it.
            let point = Bounds {
                min: self.position.map(|c| c - 0.06),
                max: self.position.map(|c| c + 0.06),
            };
            if self.struck != Some(state) && !collider.touches(world, self.mover(), point) {
                self.start_falling(random);
            } else {
                self.life += 1;
                self.removed |= self.life >= LIFETIME;
            }
            return;
        }
        let from = self.position;
        if self.in_water {
            self.velocity = self.velocity.map(|v| v * f64::from(WATER_INERTIA));
        }
        let [yaw, pitch] = facing(movement);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.yaw = lerp_rotation(self.yaw, yaw);
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        match clip_collider(world, from, to) {
            Some((struck, along)) => {
                self.position = std::array::from_fn(|a| from[a] + along * (to[a] - from[a]));
                self.strike(state_at(world, struck), random);
                self.needs_sync = true;
            }
            None => self.position = to,
        }
        if !self.in_water {
            self.velocity = self.velocity.map(|v| v * f64::from(AIR_INERTIA));
        }
        if !self.in_ground {
            let [x, y, z] = self.velocity;
            // Adding a vector turns a -0.0 into 0.0.
            self.velocity = [x + 0.0, y - GRAVITY, z + 0.0];
        }
        self.in_water = self.wet(world);
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }

    /// `onHitBlock`: it backs off a little along the way it came and stays there.
    fn strike(&mut self, state: BlockState, random: &mut LegacyRandom) {
        self.struck = Some(state);
        for a in 0..3 {
            let v = self.velocity[a];
            let sign = if v == 0.0 { 0.0 } else { v.signum() };
            self.position[a] -= sign * f64::from(0.05_f32);
        }
        self.velocity = [0.0; 3];
        self.thud = Some(1.2 / (random.next_float() * 0.2 + 0.9));
        self.set_in_ground(true);
        self.shake = SHAKE;
        self.set_critical(false);
    }

    /// `startFalling`.
    fn start_falling(&mut self, random: &mut LegacyRandom) {
        self.set_in_ground(false);
        self.velocity = self
            .velocity
            .map(|v| v * f64::from(random.next_float() * 0.2));
        self.life = 0;
    }

    /// Whether its box, shrunk a little, reaches into water.
    fn wet(&self, world: &impl BlockView) -> bool {
        let bounds = self.bounds();
        let min = bounds.min.map(|c| c + 0.001);
        let max = bounds.max.map(|c| c - 0.001);
        let [low, high] = [min, max].map(cell);
        (low[0]..=high[0]).any(|x| {
            (low[1]..=high[1]).any(|y| {
                (low[2]..=high[2]).any(|z| {
                    let water = |fluid| fluid == Fluid::WATER;
                    let state = state_at(world, [x, y, z]);
                    if !water(state.fluid()) {
                        return false;
                    }
                    let above = state_at(world, [x, y + 1, z]).fluid();
                    let height = match water(above) {
                        true => 1.0,
                        false => f32::from(state.fluid_amount()) / 9.0,
                    };
                    f64::from(y) + f64::from(height) >= min[1]
                })
            })
        })
    }
}

pub(crate) mod nbt;

#[cfg(test)]
mod tests;
