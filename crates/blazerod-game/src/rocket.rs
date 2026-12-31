//! A firework rocket in flight (`FireworkRocketEntity`): it climbs ever faster, or flies straight
//! when it was shot, until its time is over or it meets something. One used in a glide goes with
//! the glider and pushes them.

use std::ops::{Deref, DerefMut};

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use crate::arrow::{FASTEST, Target, clear_of_owner, facing, lerp_rotation, margin_of};
use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::inventory::Stack;
use crate::raycast::clip_including_border;
use crate::thrown::{Struck, first_met};

pub(crate) const SIZE: f64 = 0.25;
/// What a climbing rocket gains upwards in a tick, and by how much it speeds up sideways.
const LIFT: f64 = 0.04;
const HASTE: f64 = 1.15;
/// The deviation of the way a rocket leaves sideways, and how fast it rises at first.
const SWAY: f64 = 0.002297;
const RISE: f64 = 0.05;
/// `Fireworks.MAX_EXPLOSIONS`.
const MOST_BLASTS: usize = 256;

#[derive(Debug, Clone)]
pub struct Rocket {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub stack: Stack,
    pub owner: Option<u128>,
    /// The entity ID of the owner, for the spawn packet; 0 if unknown.
    pub(crate) owner_id: i32,
    pub(crate) left_owner: bool,
    /// Shot by a crossbow or a dispenser: it flies straight.
    pub shot: bool,
    /// The player it goes with, by entity ID: 0 once that player has died or left.
    pub(crate) attached: Option<i32>,
    pub(crate) life: i32,
    pub(crate) lifetime: i32,
    /// What it met in this tick, for the game.
    pub(crate) struck: Option<Struck>,
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for Rocket {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Rocket {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The `fireworks` of `stack`: what the stack says, or what a rocket has of itself.
fn fireworks(stack: &Stack) -> (i32, usize) {
    let own = i32::from(stack.kind.item == Item::FIREWORK_ROCKET);
    match stack.patch("fireworks") {
        None => (own, 0),
        Some(Some(Tag::Compound(data))) => {
            let flight = data.get("flight_duration").and_then(Tag::as_int);
            let blasts = match data.get("explosions") {
                Some(Tag::List(list)) => list.len().min(MOST_BLASTS),
                _ => 0,
            };
            // An unsigned byte: what a file holds as -56b flies as 200.
            (i32::from(flight.unwrap_or(0) as u8), blasts)
        }
        Some(_) => (0, 0),
    }
}

impl Rocket {
    /// One at `position` as it was read, neither aimed nor timed.
    fn bare(id: i32, uuid: u128, position: [f64; 3], stack: Stack) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            stack,
            owner: None,
            owner_id: 0,
            left_owner: false,
            shot: false,
            attached: None,
            life: 0,
            lifetime: 0,
            struck: None,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    /// A new one of `stack`, about to rise, its time drawn.
    pub(crate) fn new(
        id: i32,
        uuid: u128,
        position: [f64; 3],
        stack: Stack,
        random: &mut impl RandomSource,
    ) -> Self {
        let flights = 1 + fireworks(&stack).0;
        let mut rocket = Self::bare(id, uuid, position, stack);
        let x = random.triangle(0.0, SWAY);
        rocket.velocity = [x, RISE, random.triangle(0.0, SWAY)];
        rocket.lifetime = 10 * flights + random.next_int_bounded(6) + random.next_int_bounded(7);
        rocket.needs_sync = true;
        rocket
    }

    /// Sends it straight along `velocity`, as a crossbow or a dispenser does.
    pub(crate) fn shoot(&mut self, velocity: [f64; 3]) {
        self.shot = true;
        [self.yaw, self.pitch] = facing(velocity);
        self.velocity = velocity.map(|v| v.clamp(-FASTEST, FASTEST));
    }

    /// How many blasts it goes off with.
    pub(crate) fn blasts(&self) -> usize {
        fireworks(&self.stack).1
    }

    /// Whether its time is over.
    pub(crate) fn spent(&self) -> bool {
        self.life > self.lifetime
    }

    /// What it moves by in its next tick.
    pub(crate) fn next_movement(&self) -> [f64; 3] {
        let [x, y, z] = self.velocity;
        if self.shot || self.attached.is_some() {
            return [x, y, z];
        }
        let haste = if self.horizontal_collision {
            1.0
        } else {
            HASTE
        };
        [x * haste, y + LIFT, z * haste].map(|v| v.clamp(-FASTEST, FASTEST))
    }

    /// One tick. True when the game has something to do: the launch is to be heard, it met
    /// something, its time is over, or it goes with a glider, whom the game moves it with.
    pub(crate) fn tick(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        min_y: i32,
        targets: &[Target],
    ) -> bool {
        let movement = self.next_movement();
        self.velocity = movement;
        let from = self.position;
        let to = std::array::from_fn(|a| from[a] + movement[a]);
        let block = clip_including_border(world, from, to);
        let end = block.as_ref().map_or(to, |stop| stop.at);
        let owner = self.owner.filter(|_| !self.left_owner);
        let grown = margin_of(u32::try_from(self.life).unwrap_or(0));
        let met = first_met(targets, from, end, grown, owner);
        if self.attached.is_none() {
            self.body.travel(world, collider, false, 0.0);
            self.velocity = movement;
        }
        self.left_owner =
            self.left_owner || clear_of_owner(self.owner, self.bounds(), movement, targets);
        self.struck = match met {
            Some((id, _)) => Some(Struck::Entity(id)),
            None => block.map(|stop| Struck::Block(stop.cell, stop.face)),
        };
        let [yaw, pitch] = facing(movement);
        self.yaw = lerp_rotation(self.yaw, yaw);
        self.pitch = lerp_rotation(self.pitch, pitch);
        self.life = self.life.saturating_add(1);
        self.removed |= self.position[1] < f64::from(min_y - 64);
        let told = self.attached.is_some() || self.life == 1;
        !self.removed && (told || self.struck.is_some() || self.spent())
    }
}

pub(crate) mod nbt;

#[cfg(test)]
mod tests;
