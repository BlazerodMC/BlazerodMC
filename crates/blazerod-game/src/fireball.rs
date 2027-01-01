//! A fireball in flight, small (a blaze, a fire charge) or large (a ghast)
//! (`AbstractHurtingProjectile.tick`): it gathers speed the way it goes and loses a part of it.

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::Compound;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::arrow::{FASTEST, Target, clear_of_owner, facing, lerp_rotation, margin_of, wet};
use crate::body::Body;
use crate::collision::BlockView;
use crate::raycast::clip_including_border;
use crate::thrown::{Struck, first_met};

/// What it gains of speed at each tick, as long as nothing has turned it.
pub(crate) const ACCELERATION: f64 = 0.1;
/// What it keeps of its speed at each tick, of a blue skull, and in water.
const INERTIA: f64 = 0.95_f32 as f64;
const DANGEROUS_INERTIA: f64 = 0.73_f32 as f64;
const WATER_INERTIA: f64 = 0.8_f32 as f64;

#[derive(Debug, Clone)]
pub struct Fireball {
    pub id: i32,
    pub uuid: u128,
    /// `minecraft:small_fireball`, `minecraft:fireball` or `minecraft:wither_skull`.
    pub(crate) kind: EntityType,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    pub(crate) left_owner: bool,
    ticks: u32,
    in_water: bool,
    pub(crate) acceleration: f64,
    /// `ExplosionPower` of a large one.
    pub(crate) power: i8,
    /// A blue skull (`WitherSkull.isDangerous`).
    pub(crate) dangerous: bool,
    /// What it met in this tick, for the game.
    pub(crate) struck: Option<Struck>,
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Fireball {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Fireball {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The width and height of a fireball of `kind`.
fn size(kind: EntityType) -> f64 {
    if kind == EntityType::SMALL_FIREBALL || kind == EntityType::WITHER_SKULL {
        0.3125
    } else {
        1.0
    }
}

impl Fireball {
    /// One of `kind` at `position`, still.
    pub(crate) fn new(id: i32, uuid: u128, kind: EntityType, position: [f64; 3]) -> Self {
        let size = size(kind);
        Self {
            id,
            uuid,
            kind,
            body: Body::new(size, size, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            owner: None,
            owner_id: 0,
            left_owner: false,
            ticks: 0,
            in_water: false,
            acceleration: ACCELERATION,
            power: 1,
            dangerous: false,
            struck: None,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    /// Sets it going towards `direction` (`assignDirectionalMovement`): the speed is the
    /// acceleration, whatever the length of `direction`.
    pub(crate) fn launch(&mut self, direction: [f64; 3]) {
        let way = normalized(direction);
        let velocity = way.map(|v| v * self.acceleration);
        [self.yaw, self.pitch] = facing(velocity);
        self.velocity = velocity;
        self.needs_sync = true;
    }

    /// `ProjectileDeflection.REVERSE`: back at half its speed, and it gathers half as fast.
    pub(crate) fn turn_back(&mut self, random: &mut LegacyRandom) {
        self.yaw += 170.0 + random.next_float() * 20.0;
        self.velocity = self.velocity.map(|v| v * -0.5);
        self.acceleration *= 0.5;
        self.struck = None;
        self.needs_sync = true;
    }

    /// `ProjectileDeflection.AIM_DEFLECT` by a blow or a projectile: it goes the way `by` looks
    /// at a block a tick, is theirs, and gathers speed as a new one does.
    pub(crate) fn redirect(&mut self, by: Option<(i32, u128, [f64; 3])>) {
        if let Some((id, owner, look)) = by {
            self.velocity = look;
            (self.owner, self.owner_id) = (Some(owner), id);
        } else {
            (self.owner, self.owner_id) = (None, 0);
        }
        self.acceleration = ACCELERATION;
        self.struck = None;
        self.needs_sync = true;
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(&mut self, world: &impl BlockView, min_y: i32, targets: &[Target]) {
        self.ticks = self.ticks.saturating_add(1);
        let inertia = if self.in_water {
            WATER_INERTIA
        } else if self.dangerous {
            DANGEROUS_INERTIA
        } else {
            INERTIA
        };
        let way = normalized(self.velocity);
        self.velocity = std::array::from_fn(|a| {
            let gained = (self.velocity[a] + way[a] * self.acceleration) * inertia;
            gained.clamp(-FASTEST, FASTEST)
        });
        let movement = self.velocity;
        let from = self.position;
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        let owner = self.owner.filter(|_| !self.left_owner);
        let met = first_met(targets, from, end, margin_of(self.ticks), owner);
        self.position = met.map_or(end, |(_, at)| at);
        let [yaw, pitch] = facing(movement);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.in_water = wet(self.bounds(), world);
        self.left_owner =
            self.left_owner || clear_of_owner(self.owner, self.bounds(), movement, targets);
        self.struck = match met {
            Some((id, _)) => Some(Struck::Entity(id)),
            None => block.map(|stop| Struck::Block(stop.cell, stop.face)),
        };
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }
}

/// `Vec3.normalize`.
fn normalized(vector: [f64; 3]) -> [f64; 3] {
    let length = vector.iter().map(|v| v * v).sum::<f64>().sqrt();
    if length < 1.0e-5 {
        [0.0; 3]
    } else {
        vector.map(|v| v / length)
    }
}

pub(crate) mod nbt;
