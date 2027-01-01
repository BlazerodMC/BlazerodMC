//! The bobber of a fishing rod (`FishingHook`): it flies, floats or holds on to what it met.
//! Its owner is asked after in [`crate::game`].

use std::ops::{Deref, DerefMut};

use blazerod_data::Fluid;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::arrow::{Target, clear_of_owner, facing, lerp_rotation, margin_of};
use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Bounds, Collider};
use crate::entities::described::kept;
use crate::fluid::current;
use crate::mob::surface;
use crate::raycast::clip_including_border;
use crate::thrown::first_along;

pub(crate) mod catch;

const SIZE: f64 = 0.25;
const GRAVITY: f64 = 0.03;
/// The share of its way it keeps after a tick.
const DRAG: f64 = 0.92;
/// How long it lies on the ground before it goes.
const LAID_FOR: u32 = 1200;

#[derive(Debug, Clone)]
pub struct Bobber {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub owner: u128,
    /// The entity ID of the owner, for the spawn packet.
    pub(crate) owner_id: i32,
    /// What it holds on to.
    pub(crate) hooked: Option<i32>,
    /// The one which sent it back (`lastDeflectedBy`).
    deflected: Option<i32>,
    /// It has reached water and floats.
    pub(crate) floating: bool,
    /// The items near, which it can catch besides the living.
    pub(crate) near: Vec<(i32, Bounds)>,
    /// What Lure takes from the wait, in ticks, and the luck of the rod.
    pub(crate) lure: i32,
    pub(crate) luck: i32,
    /// The ticks left to reel in what bites.
    pub(crate) nibble: i32,
    until_lured: i32,
    until_hooked: i32,
    fish_angle: f32,
    pub(crate) biting: bool,
    /// Whether it has been in open water since a fish came near.
    pub(crate) open_water: bool,
    out_of_water: u8,
    /// It floats and is in water at this tick.
    pub(crate) wet: bool,
    left_owner: bool,
    /// Ticks lived, and ticks lain on the ground.
    ticks: u32,
    laid: u32,
    /// What it holds has changed and is to be told.
    pub(crate) dirty: bool,
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// Never written to a file: only the tags a command gives are in it.
    saved: Option<Box<Compound>>,
}

impl Deref for Bobber {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Bobber {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl Bobber {
    /// `noSave`.
    #[expect(clippy::unused_self, reason = "asked of every entity alike")]
    pub(crate) fn save(&self) -> Compound {
        Compound::new()
    }

    /// Cast by a player who has their eyes at `eyes` and looks at `[yaw, pitch]`.
    pub(crate) fn cast(
        id: i32,
        uuid: u128,
        owner: (i32, u128),
        eyes: [f64; 3],
        [yaw, pitch]: [f32; 2],
        random: &mut LegacyRandom,
    ) -> Self {
        use blazerod_worldgen::mth::{cos, sin};
        let turn = std::f32::consts::PI / 180.0;
        let around = -yaw * turn - std::f32::consts::PI;
        let (y_cos, y_sin) = (cos(around), sin(around));
        let x_cos = -cos(-pitch * turn);
        let x_sin = sin(-pitch * turn);
        let [x, y, z] = eyes;
        let from = [x - f64::from(y_sin) * 0.3, y, z - f64::from(y_cos) * 0.3];
        let way = [
            f64::from(-y_sin),
            f64::from((-(x_sin / x_cos)).clamp(-5.0, 5.0)),
            f64::from(-y_cos),
        ];
        let length = way.iter().map(|v| v * v).sum::<f64>().sqrt();
        let velocity = way.map(|v| v * (0.6 / length + random.triangle(0.5, 0.010_336_5)));
        let [yaw, pitch] = facing(velocity);
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, from, velocity),
            yaw,
            pitch,
            owner: owner.1,
            owner_id: owner.0,
            hooked: None,
            deflected: None,
            floating: false,
            near: Vec::new(),
            lure: 0,
            luck: 0,
            nibble: 0,
            until_lured: 0,
            until_hooked: 0,
            fish_angle: 0.0,
            biting: false,
            open_water: true,
            out_of_water: 0,
            wet: false,
            left_owner: false,
            ticks: 0,
            laid: 0,
            dirty: false,
            needs_sync: true,
            removed: false,
            saved: None,
        }
    }

    /// `ProjectileDeflection.REVERSE`: `by` sends it back, and is not met again.
    pub(crate) fn turn_back(&mut self, by: i32, random: &mut LegacyRandom) {
        self.hook(None);
        self.deflected = Some(by);
        self.yaw += 170.0 + random.next_float() * 20.0;
        self.velocity = self.velocity.map(|v| v * -0.5);
        self.needs_sync = true;
    }

    pub(crate) fn hook(&mut self, target: Option<i32>) {
        self.dirty |= self.hooked != target;
        self.hooked = target;
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        targets: &[Target],
    ) {
        // Water which runs carries it (`Entity.updateFluidInteraction`).
        let push = current(world, self.bounds());
        for (v, by) in self.velocity.iter_mut().zip(push) {
            *v += by;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.left_owner = self.left_owner
            || clear_of_owner(Some(self.owner), self.bounds(), self.velocity, targets);
        self.laid = if self.on_ground { self.laid + 1 } else { 0 };
        if self.laid >= LAID_FOR || self.position[1] < f64::from(min_y - 64) {
            self.removed = true;
            return;
        }
        let at = cell(self.position);
        let state = state_at(world, at);
        let wet = state.fluid() == Fluid::WATER;
        let depth = match wet {
            true => (surface(world, at, state) - f64::from(at[1])) as f32,
            false => 0.0,
        };
        if !self.floating {
            // What it holds is followed by the game.
            if self.hooked.is_some() {
                self.velocity = [0.0; 3];
                return;
            }
            if depth > 0.0 {
                self.velocity = [0, 1, 2].map(|a| self.velocity[a] * [0.3, 0.2, 0.3][a]);
                self.floating = true;
                return;
            }
            self.meet(world, targets);
        } else {
            let [x, y, z] = self.velocity;
            let mut force = self.position[1] + y - f64::from(at[1]) - f64::from(depth);
            if force.abs() < 0.01 {
                force += f64::from(force > 0.0) * 0.1 - f64::from(force < 0.0) * 0.1;
            }
            let pull = force * f64::from(random.next_float()) * 0.2;
            self.velocity = [x * 0.9, y - pull, z * 0.9];
            self.open_water = (self.nibble <= 0 && self.until_hooked <= 0)
                || self.open_water && self.out_of_water < 10 && Self::open_water_at(world, at);
            self.wet = depth > 0.0;
            if self.wet {
                self.out_of_water = self.out_of_water.saturating_sub(1);
                if self.biting {
                    let jerk = random.next_float() * random.next_float();
                    self.velocity[1] -= 0.1 * f64::from(jerk);
                }
            } else {
                self.out_of_water = (self.out_of_water + 1).min(10);
            }
        }
        if !wet && !self.on_ground && self.hooked.is_none() {
            self.velocity[1] -= GRAVITY;
        }
        self.body.travel(world, collider, false, GRAVITY);
        let [yaw, pitch] = facing(self.velocity);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
        if !self.floating && (self.on_ground || self.horizontal_collision) {
            self.velocity = [0.0; 3];
        }
        self.velocity = self.velocity.map(|v| v * DRAG);
    }

    /// The block or the body on the way of this tick.
    fn meet(&mut self, world: &impl BlockView, targets: &[Target]) {
        let from = self.position;
        let to = std::array::from_fn(|a| from[a] + self.velocity[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        let margin = margin_of(self.ticks);
        let living = targets
            .iter()
            .filter(|target| target.hittable && (self.left_owner || target.uuid != self.owner))
            .filter(|target| Some(target.id) != self.deflected)
            .map(|target| (target.id, target.bounds));
        let boxes = living.chain(self.near.iter().copied());
        let met = first_along(boxes, from, end, margin);
        if let Some((id, _)) = met {
            self.hook(Some(id));
        } else if let Some(stop) = block {
            // As long as the distance to what was met, squared.
            let reach: f64 = (0..3).map(|a| (stop.at[a] - from[a]).powi(2)).sum();
            let length = self.velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
            if length > 0.0 {
                self.velocity = self.velocity.map(|v| v / length * reach);
            }
        }
    }
}

kept!(Bobber, Compound::new);
