//! An armor stand (`ArmorStand`). The game places it, dresses it and breaks it
//! (`game/armor_stands.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::inventory::Stack;

pub(crate) const WIDTH: f64 = 0.5;
pub(crate) const HEIGHT: f64 = 1.975;
/// `LivingEntity`'s gravity, and what is kept of the speed each tick.
const GRAVITY: f64 = 0.08;
const AIR: f64 = 0.91;
const FALLING_DRAG: f64 = 0.98;
/// The friction of a block which has none of its own.
const FRICTION: f64 = 0.6;
/// What is too slow to count as moving.
const STILL: f64 = 0.003;

/// The places of what it wears and holds.
pub const HEAD: usize = 0;
pub const CHEST: usize = 1;
pub const LEGS: usize = 2;
pub const FEET: usize = 3;
pub const MAIN_HAND: usize = 4;
pub const OFF_HAND: usize = 5;

/// Head, body, left arm, right arm, left leg and right leg, in degrees.
pub type Pose = [[f32; 3]; 6];

pub(crate) const STANDING: Pose = [
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [-10.0, 0.0, -10.0],
    [-15.0, 0.0, 10.0],
    [-1.0, 0.0, -1.0],
    [1.0, 0.0, 1.0],
];

#[derive(Debug, Clone)]
pub struct ArmorStand {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub yaw: f32,
    pub(crate) small: bool,
    pub(crate) show_arms: bool,
    pub(crate) no_base_plate: bool,
    pub(crate) marker: bool,
    pub(crate) invisible: bool,
    pub(crate) no_gravity: bool,
    /// `DisabledSlots`: what cannot be taken, put or changed, by slot.
    pub(crate) disabled: i32,
    pub(crate) pose: Pose,
    /// By [`HEAD`] to [`OFF_HAND`].
    pub equipment: [Option<Stack>; 6],
    /// The tick of the last blow which did not break it.
    pub(crate) last_hit: Option<i64>,
    pub(crate) needs_sync: bool,
    /// The places whose stack changed since those who see it were told, as bits.
    pub(crate) changed: u8,
    pub(crate) removed: bool,
    saved: Option<Box<Compound>>,
}

impl Deref for ArmorStand {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for ArmorStand {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl ArmorStand {
    /// A bare one standing at `position`.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(WIDTH, HEIGHT, position, [0.0; 3]),
            yaw: 0.0,
            small: false,
            show_arms: false,
            no_base_plate: false,
            marker: false,
            invisible: false,
            no_gravity: false,
            disabled: 0,
            pose: STANDING,
            equipment: Default::default(),
            last_hit: None,
            needs_sync: false,
            changed: 0,
            removed: false,
            saved: None,
        }
    }

    pub(crate) fn kind() -> EntityType {
        EntityType::ARMOR_STAND
    }

    /// Gives it the box of its kind: a small one is half, a marker has none.
    pub(crate) fn resize(&mut self) {
        let scale = match (self.marker, self.small) {
            (true, _) => 0.0,
            (false, true) => 0.5,
            (false, false) => 1.0,
        };
        let mut body = Body::new(WIDTH * scale, HEIGHT * scale, self.position, self.velocity);
        body.on_ground = self.on_ground;
        self.body = body;
    }

    pub(crate) fn invulnerable(&self) -> bool {
        self.tag("Invulnerable").and_then(Tag::as_int).unwrap_or(0) != 0
    }

    /// It falls, unless it is a marker or has no gravity.
    pub(crate) fn tick(&mut self, world: &impl BlockView, collider: &mut Collider, min_y: i32) {
        // `checkBelowWorld`: far under the world it is gone, with all it wore.
        self.removed |= self.position[1] < f64::from(min_y - 64);
        if self.marker || self.no_gravity {
            return;
        }
        for v in &mut self.body.velocity {
            if v.abs() < STILL {
                *v = 0.0;
            }
        }
        let friction = if self.on_ground { FRICTION * AIR } else { AIR };
        let before = self.position;
        self.body.travel(world, collider, false, GRAVITY);
        let [x, y, z] = self.velocity;
        self.velocity = [x * friction, (y - GRAVITY) * FALLING_DRAG, z * friction];
        self.needs_sync |= self.position != before;
    }
}

crate::entities::described::kept!(ArmorStand, Compound::new);
