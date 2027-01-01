//! An armor stand (`ArmorStand`). The game places it, dresses it and breaks it
//! (`game/armor_stands.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::{BlockState, EntityType};
use blazerod_nbt::{Compound, Tag};

use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::fluid::current;
use crate::inventory::Stack;
use crate::mob::met_water;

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
/// What is kept of the speed in water.
const WATER: f64 = 0.8;

/// How one which came to rest stood: while this holds it has nothing to move.
#[derive(Debug, Clone, PartialEq)]
struct Rest {
    position: [f64; 3],
    velocity: [f64; 3],
    /// The blocks of the cells it fills and of those under them.
    around: Vec<Option<BlockState>>,
}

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
    rest: Option<Box<Rest>>,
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
            rest: None,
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

    fn around(&self, world: &impl BlockView) -> Vec<Option<BlockState>> {
        let bounds = self.body.bounds();
        let from = bounds.min.map(|c| c.floor() as i32);
        let to = bounds.max.map(|c| (c - 1.0e-7).floor() as i32);
        let mut states = Vec::new();
        for x in from[0]..=to[0] {
            for y in from[1] - 1..=to[1] {
                for z in from[2]..=to[2] {
                    states.push(world.block_state(x, y, z));
                }
            }
        }
        states
    }

    /// Whether it is where it came to rest, with the same around it.
    fn rests(&self, world: &impl BlockView) -> bool {
        self.rest.as_ref().is_some_and(|rest| {
            rest.position == self.position
                && rest.velocity == self.velocity
                && rest.around == self.around(world)
        })
    }

    /// It falls, and running water carries it, unless it is a marker or has no gravity. Returns
    /// whether it was moved through the world, which one at rest is not.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        min_y: i32,
    ) -> bool {
        // `checkBelowWorld`: far under the world it is gone, with all it wore.
        self.removed |= self.position[1] < f64::from(min_y - 64);
        if self.marker || self.no_gravity || self.rests(world) {
            return false;
        }
        let push = current(world, self.body.bounds());
        for (v, push) in self.body.velocity.iter_mut().zip(push) {
            *v += push;
            if v.abs() < STILL {
                *v = 0.0;
            }
        }
        let wet = met_water(world, &self.body, self.position);
        let friction = match (wet, self.on_ground) {
            (true, _) => WATER,
            (false, true) => FRICTION * AIR,
            (false, false) => AIR,
        };
        let before = self.position;
        self.body.travel(world, collider, false, GRAVITY);
        let [x, y, z] = self.velocity;
        // `travelInWater`: it sinks a sixteenth as fast.
        let y = match wet {
            true => y * WATER - GRAVITY / 16.0,
            false => (y - GRAVITY) * FALLING_DRAG,
        };
        self.velocity = [x * friction, y, z * friction];
        let moved = self.position != before;
        self.needs_sync |= moved;
        let still = !moved && !wet && self.on_ground && x == 0.0 && z == 0.0;
        self.rest = still.then(|| {
            Box::new(Rest {
                position: self.position,
                velocity: self.velocity,
                around: self.around(world),
            })
        });
        true
    }
}

crate::entities::described::kept!(ArmorStand, Compound::new);
