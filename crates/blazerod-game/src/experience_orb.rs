//! An experience orb (`world/entity/ExperienceOrb`): what one tick does to it. `orbs` has what they
//! do to each other.
//!
//! Not handled, as for items: damage, and the blocks that act on what
//! is inside them. A new orb inside a block is not moved to a free place (`unstuckIfPossible`).

use blazerod_data::Item;
use std::ops::{Deref, DerefMut};

use blazerod_data::Fluid;
use blazerod_nbt::Compound;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::body::{Body, cell, state_at};
use crate::collision::{BlockView, Collider};
use crate::fluid::push;

/// `sized(0.5F, 0.5F)`.
const SIZE: f64 = 0.5;
/// The default eye height: 0.85 of the height.
const EYES: f64 = 0.425;
const GRAVITY: f64 = 0.03;
const FRICTION: f32 = 0.98;
pub const LIFETIME: i32 = 6000;
/// `MAX_FOLLOW_DIST`.
const FOLLOWS: f64 = 8.0;
/// The values an amount is cut into (`getExperienceValue`), besides 1.
const VALUES: [i32; 10] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3];

/// The value of the orb which takes the largest part of `amount`.
#[must_use]
pub fn value_of(amount: i32) -> i32 {
    VALUES.into_iter().find(|&v| amount >= v).unwrap_or(1)
}

/// A player an orb may follow: one who is not a spectator.
#[derive(Debug, Clone, Copy)]
pub struct Follower {
    pub id: i32,
    pub position: [f64; 3],
    pub eye_height: f64,
    /// Where its head is turned, across.
    pub yaw: f32,
    pub height: f64,
    pub width: f64,
    pub alive: bool,
    /// A monster may go after it: alive, in a mode which can be hurt, outside peaceful.
    pub attackable: bool,
    /// Of the range at which a monster notices it (`getVisibilityPercent`).
    pub visibility: f64,
    /// What is in the main hand and in the other one.
    pub hands: [Item; 2],
    /// The sneak key is held (`isDiscrete`), whatever the pose.
    pub crouching: bool,
    /// Something it wears keeps piglins friendly (`piglin_safe_armor`).
    pub gilded: bool,
    /// Who it is, for what remembers somebody.
    pub uuid: u128,
}

#[cfg(test)]
impl Surroundings<'_> {
    /// No player around.
    pub(crate) fn alone(min_y: i32) -> Self {
        Self {
            followers: &[],
            min_y,
            max_y: 319,
            game_time: 0,
            darken: 0,
            sea_level: 63,
            fast_lava: false,
            griefing: true,
            peaceful: false,
            difficulty: 2,
            simulated: &|_| true,
            targets: {
                static NOBODY: crate::arrow::Targets = crate::arrow::Targets {
                    players: Vec::new(),
                    near: std::collections::BTreeMap::new(),
                    looked: 0,
                    walked: 0,
                };
                &NOBODY
            },
        }
    }
}

/// What the tick of an orb reads of the level.
pub struct Surroundings<'a> {
    pub followers: &'a [Follower],
    pub min_y: i32,
    /// Its highest block.
    pub max_y: i32,
    pub game_time: i64,
    /// Those the arrows may strike.
    pub targets: &'a crate::arrow::Targets,
    /// `getSkyDarken`, which creatures weigh the light with.
    pub darken: u8,
    pub(crate) sea_level: i32,
    /// `minecraft:gameplay/fast_lava`, which only the Nether has.
    pub fast_lava: bool,
    /// The game rule `mob_griefing`.
    pub griefing: bool,
    /// Whether the difficulty is peaceful.
    pub peaceful: bool,
    /// The id of the difficulty.
    pub difficulty: u8,
    /// `inEntityTickingRange`: whether the entities of the chunk at `[x, z]` are within the
    /// simulation distance. Those of the ticking list beyond it are only checked for leaving.
    pub simulated: &'a dyn Fn([i32; 2]) -> bool,
}

#[derive(Debug, Clone)]
pub struct ExperienceOrb {
    pub id: i32,
    pub uuid: u128,
    pub body: Body,
    pub yaw: f32,
    /// `NoGravity`, which only an entity file or a command gives.
    pub no_gravity: bool,
    pub age: i32,
    pub health: i32,
    pub value: i32,
    /// How many orbs of this value it stands for.
    pub count: i32,
    /// The player it moves towards.
    pub following: Option<i32>,
    /// Ticks lived (`tickCount`).
    pub(crate) ticks: u32,
    /// To be announced without waiting for the interval (`needsSync`).
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for ExperienceOrb {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for ExperienceOrb {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl ExperienceOrb {
    /// An orb as it is, still.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], value: i32) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            no_gravity: false,
            age: 0,
            health: 5,
            value,
            count: 1,
            following: None,
            ticks: 0,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    /// `new ExperienceOrb(level, pos, roughly, value)`: thrown up, on the side `roughly` points
    /// to if it points anywhere.
    #[must_use]
    pub fn thrown(
        id: i32,
        uuid: u128,
        position: [f64; 3],
        roughly: [f64; 3],
        value: i32,
        random: &mut LegacyRandom,
    ) -> Self {
        let mut orb = Self::new(id, uuid, position, value);
        orb.yaw = random.next_float() * 360.0;
        let mut side = || (random.next_double() * 0.2 - 0.1) * 2.0;
        let x = side();
        let y = random.next_double() * 0.2 * 2.0;
        let mut side = || (random.next_double() * 0.2 - 0.1) * 2.0;
        orb.velocity = [x, y, side()];
        let along: f64 = (0..3).map(|a| roughly[a] * orb.velocity[a]).sum();
        if roughly.iter().any(|&c| c != 0.0) && along < 0.0 {
            orb.velocity = orb.velocity.map(|v| -v);
        }
        let ahead = normalized(roughly);
        orb.position = [0, 1, 2].map(|a| position[a] + ahead[a] * (SIZE * 0.5));
        orb
    }

    /// `getGravity`.
    fn gravity(&self) -> f64 {
        if self.no_gravity { 0.0 } else { GRAVITY }
    }

    /// `canMerge`, with an orb of identity `id` and value `value`.
    pub(crate) fn joins(&self, id: i32, value: i32) -> bool {
        !self.removed && self.id.wrapping_sub(id) % GROUPS == 0 && self.value == value
    }

    /// `tick` up to the merge: it moves in the fluid it is in. Returns whether its box was in a
    /// block (`None`: it fell out of the world).
    pub(crate) fn float(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        around: &Surroundings,
    ) -> Option<bool> {
        self.ticks = self.ticks.wrapping_add(1);
        if self.position[1] < f64::from(around.min_y - 64) {
            self.removed = true;
            return None;
        }
        let colliding = self.collides(world, collider, [0.0; 3]);
        // `applyCurrentsTo` adds its impulse: a -0.0 turns into 0.0.
        if state_at(world, cell(self.position)).fluid() != Fluid::EMPTY {
            let add = push(world, self.bounds(), self.velocity, around.fast_lava);
            self.velocity = std::array::from_fn(|a| self.velocity[a] + add[a]);
        }
        if self.under_water(world) {
            let [x, y, z] = self.velocity;
            let drag = f64::from(0.99_f32);
            let rise = (y + f64::from(5.0e-4_f32)).min(f64::from(0.06_f32));
            self.velocity = [x * drag, rise, z * drag];
        } else if !colliding && !self.no_gravity {
            // Adding the whole vector turns a -0.0 into 0.0.
            let [x, y, z] = self.velocity;
            self.velocity = [x + 0.0, y - GRAVITY, z + 0.0];
        }
        if state_at(world, cell(self.position)).fluid() == Fluid::LAVA {
            // `setSynchronizedRandomSeed`: the client draws the same.
            random_in_lava(self, around.game_time);
        }
        Some(colliding)
    }

    fn collides(&self, world: &impl BlockView, collider: &mut Collider, by: [f64; 3]) -> bool {
        collider.touches(world, self.mover(), self.bounds().moved(by))
    }

    fn under_water(&self, world: &impl BlockView) -> bool {
        let eyes = [self.position[0], self.position[1] + EYES, self.position[2]];
        let at = cell(eyes);
        let state = state_at(world, at);
        if state.fluid() != Fluid::WATER {
            return false;
        }
        let above = state_at(world, [at[0], at[1] + 1, at[2]]).fluid();
        let height = if above == Fluid::WATER {
            1.0
        } else {
            f32::from(state.fluid_amount()) / 9.0
        };
        eyes[1] < f64::from(at[1]) + f64::from(height)
    }

    /// `followNearbyPlayer`.
    fn follow(&mut self, followers: &[Follower]) {
        let position = self.position;
        let distance = |player: &Follower| -> f64 {
            (0..3)
                .map(|a| (player.position[a] - position[a]).powi(2))
                .sum()
        };
        let kept = self.following.and_then(|id| {
            let player = followers.iter().find(|player| player.id == id)?;
            (distance(player) <= FOLLOWS * FOLLOWS).then_some(*player)
        });
        let followed = kept.or_else(|| {
            let near = followers
                .iter()
                .filter(|player| distance(player) < FOLLOWS * FOLLOWS);
            let nearest = near.min_by(|a, b| distance(a).total_cmp(&distance(b)));
            // The nearest one, or none: a dead one does not give its place.
            nearest.filter(|player| player.alive).copied()
        });
        self.following = followed.map(|player| player.id);
        if let Some(player) = followed {
            let [x, y, z] = player.position;
            let delta = [
                x - position[0],
                y + player.eye_height / 2.0 - position[1],
                z - position[2],
            ];
            let length: f64 = delta.iter().map(|c| c * c).sum();
            let power = 1.0 - length.sqrt() / FOLLOWS;
            let towards = normalized(delta);
            for a in 0..3 {
                self.velocity[a] += towards[a] * (power * power * 0.1);
            }
        }
    }

    /// The end of the tick, after the merge: it follows, moves, and ages.
    pub(crate) fn drift(
        &mut self,
        colliding: bool,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        around: &Surroundings,
    ) {
        self.follow(around.followers);
        if self.following.is_none() && colliding && self.collides(world, collider, self.velocity) {
            self.body.leave_block(world, random);
            self.needs_sync = true;
        }
        let falling = self.velocity[1];
        let gravity = self.gravity();
        let covered = self.body.travel(world, collider, false, gravity);
        self.body.step_on(world, false);
        self.body.fall(covered);
        let mut friction = FRICTION;
        if self.on_ground {
            friction *= state_at(world, self.below(0.999_999)).block().friction();
        }
        self.velocity = self.velocity.map(|v| v * f64::from(friction));
        if self.vertical_collision && self.on_ground && falling < -gravity {
            self.velocity[1] = -falling * 0.4;
        }
        self.age += 1;
        self.removed |= self.age >= LIFETIME;
    }
}

/// `ORB_GROUPS_PER_AREA`.
pub(crate) const GROUPS: i32 = 40;

/// Lava throws the orb about, as a generator seeded by its UUID and the time draws.
fn random_in_lava(orb: &mut ExperienceOrb, game_time: i64) {
    let mut random = LegacyRandom::new(orb.uuid as u64 as i64 ^ game_time);
    let mut side = || f64::from((random.next_float() - random.next_float()) * 0.2);
    let x = side();
    let z = side();
    orb.velocity = [x, f64::from(0.2_f32), z];
    orb.needs_sync = true;
}

/// `Vec3.normalize`.
fn normalized(vector: [f64; 3]) -> [f64; 3] {
    let length = vector.iter().map(|c| c * c).sum::<f64>().sqrt();
    if length < f64::from(1.0e-5_f32) {
        [0.0; 3]
    } else {
        vector.map(|c| c / length)
    }
}

mod nbt;
mod orbs;

pub(crate) use orbs::shares;

#[cfg(test)]
mod tests;
