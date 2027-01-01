//! The items thrown as projectiles (`ThrowableItemProjectile`): snowballs, eggs and their kin. They fly until
//! they meet a block or a body, where they break.

use std::ops::{Deref, DerefMut};

use blazerod_data::{EntityType, Item};
use blazerod_nbt::Compound;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::arrow::{FASTEST, Target, clear_of_owner, facing, lerp_rotation, margin_of, wet};
use crate::block::Direction;
use crate::body::Body;
use crate::collision::{BlockView, Bounds};
use crate::inventory::{Stack, item_tagged};
use crate::raycast::{clip_including_border, enter_box};

const SIZE: f64 = 0.25;
const GRAVITY: f64 = 0.03;
const POTION_GRAVITY: f64 = 0.05;
const BOTTLE_GRAVITY: f64 = 0.07;
const AIR_INERTIA: f32 = 0.99;
const WATER_INERTIA: f32 = 0.8;
/// Entity type and the item it looks like when nothing says otherwise.
const KINDS: [(EntityType, Item); 6] = [
    (EntityType::SNOWBALL, Item::SNOWBALL),
    (EntityType::EGG, Item::EGG),
    (EntityType::ENDER_PEARL, Item::ENDER_PEARL),
    (EntityType::SPLASH_POTION, Item::SPLASH_POTION),
    (EntityType::LINGERING_POTION, Item::LINGERING_POTION),
    (EntityType::EXPERIENCE_BOTTLE, Item::EXPERIENCE_BOTTLE),
];

/// What a projectile broke against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Struck {
    /// The block met and the face it was entered by.
    Block([i32; 3], Direction),
    Entity(i32),
}

#[derive(Debug, Clone)]
pub struct Thrown {
    pub id: i32,
    pub uuid: u128,
    pub(crate) kind: EntityType,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    /// What it looks like.
    pub stack: Stack,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    /// `LeftOwner`: it has been clear of its shooter, whom it may now strike.
    pub(crate) left_owner: bool,
    /// Where it was before its latest move (`oldPosition`).
    pub(crate) last: [f64; 3],
    /// Ticks lived (`tickCount`).
    pub(crate) ticks: u32,
    in_water: bool,
    /// What it broke against in this tick, for the game.
    pub(crate) struck: Option<Struck>,
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Thrown {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Thrown {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The type of the entity which the item `item` throws, if it is one of these.
pub(crate) fn kind_of(item: Item) -> Option<EntityType> {
    // The three eggs are one `EggItem`, as the tag says.
    if item_tagged(item, "minecraft:eggs") {
        return Some(EntityType::EGG);
    }
    let found = KINDS.iter().find(|(_, of)| *of == item);
    found.map(|&(kind, _)| kind)
}

impl Thrown {
    /// One of `kind` at `position`, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, kind: EntityType, position: [f64; 3], stack: Stack) -> Self {
        Self {
            id,
            uuid,
            kind,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            stack,
            owner: None,
            owner_id: 0,
            left_owner: false,
            last: position,
            ticks: 0,
            in_water: false,
            struck: None,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    /// Sets it going at `velocity`, turned that way.
    pub(crate) fn launch(&mut self, velocity: [f64; 3]) {
        [self.yaw, self.pitch] = facing(velocity);
        self.velocity = velocity.map(|v| v.clamp(-FASTEST, FASTEST));
        self.needs_sync = true;
    }

    /// `ProjectileDeflection.REVERSE`.
    pub(crate) fn turn_back(&mut self, random: &mut LegacyRandom) {
        self.yaw += 170.0 + random.next_float() * 20.0;
        self.velocity = self.velocity.map(|v| v * -0.5);
        self.needs_sync = true;
    }

    /// What it moves by in its next tick: gravity, then the drag of air or water.
    pub(crate) fn next_movement(&self) -> [f64; 3] {
        let inertia = match self.in_water {
            true => WATER_INERTIA,
            false => AIR_INERTIA,
        };
        let gravity = match self.kind {
            EntityType::SPLASH_POTION | EntityType::LINGERING_POTION => POTION_GRAVITY,
            EntityType::EXPERIENCE_BOTTLE => BOTTLE_GRAVITY,
            _ => GRAVITY,
        };
        let [x, y, z] = self.velocity;
        [x, y - gravity, z].map(|v| v * f64::from(inertia))
    }

    /// One tick. `min_y` is the lowest height of the dimension.
    pub(crate) fn tick(&mut self, world: &impl BlockView, min_y: i32, targets: &[Target]) {
        self.in_water = wet(self.bounds(), world);
        self.ticks = self.ticks.wrapping_add(1);
        self.velocity = self.next_movement();
        let from = self.position;
        self.last = from;
        let to = std::array::from_fn(|a| from[a] + self.velocity[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        let met = self.meets(targets, from, end);
        self.position = met.map_or(end, |(_, at)| at);
        let [yaw, pitch] = facing(self.velocity);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.left_owner =
            self.left_owner || clear_of_owner(self.owner, self.bounds(), self.velocity, targets);
        self.struck = match met {
            Some((id, _)) => Some(Struck::Entity(id)),
            None => block.map(|stop| Struck::Block(stop.cell, stop.face)),
        };
        self.removed |= self.position[1] < f64::from(min_y - 64);
    }

    /// `getEntityHitResult`: the target whose box, widened by up to 0.3 as the projectile ages,
    /// is entered first on the way from `from` to `to`, and where.
    fn meets(&self, targets: &[Target], from: [f64; 3], to: [f64; 3]) -> Option<(i32, [f64; 3])> {
        let owner = self.owner.filter(|_| !self.left_owner);
        first_met(targets, from, to, margin_of(self.ticks), owner)
    }
}

/// The target, but `spared`, whose box widened by `margin` is entered first on the way from `from`
/// to `to`, and where.
pub(crate) fn first_met(
    targets: &[Target],
    from: [f64; 3],
    to: [f64; 3],
    margin: f64,
    spared: Option<u128>,
) -> Option<(i32, [f64; 3])> {
    let met = targets
        .iter()
        .filter(|target| Some(target.uuid) != spared && target.hittable)
        .map(|target| (target.id, target.bounds));
    first_along(met, from, to, margin)
}

/// The first of these boxes on the way `from` a point `to` another, each grown by `margin`, and
/// where.
pub(crate) fn first_along(
    boxes: impl Iterator<Item = (i32, Bounds)>,
    from: [f64; 3],
    to: [f64; 3],
    margin: f64,
) -> Option<(i32, [f64; 3])> {
    let met = boxes.filter_map(|(id, Bounds { min, max })| {
        let along = enter_box(min.map(|c| c - margin), max.map(|c| c + margin), from, to)?;
        Some((id, along))
    });
    let (id, along) = met.min_by(|a, b| a.1.total_cmp(&b.1))?;
    let at = std::array::from_fn(|a| from[a] + along * (to[a] - from[a]));
    Some((id, at))
}

pub(crate) mod nbt;

#[cfg(test)]
mod tests;
