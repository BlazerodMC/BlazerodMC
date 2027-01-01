//! How a ghast floats: a place drawn near it, a push towards it every few ticks while nothing is
//! in the way, and no gravity. And how it charges and shoots.

use blazerod_data::EntityType;
use blazerod_worldgen::mth;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::Seen;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds, Collider, Mover};

/// How far each way a place to float to is drawn.
const AROUND: f32 = 16.0;
/// A new place is drawn once the one wanted is nearer than this, or farther than that.
const THERE: f64 = 1.0;
const TOO_FAR: f64 = 3600.0;
/// What one push adds, for each unit of the flying speed.
const PUSH: f64 = 5.0 / 3.0;
/// The ticks between two pushes: at least, and drawn on top.
const BETWEEN: i32 = 2;
const DRAWN: i32 = 5;
/// The drag in the air, in water and in lava (`travelFlying`).
const DRAG: [f64; 3] = [0.91_f32 as f64, 0.8_f32 as f64, 0.5];
/// Within this the target is faced and shot at.
const SIGHT: f64 = 64.0;
/// The charge at which it warns, at which it shoots, and after a shot.
const WARNS: i32 = 10;
const SHOOTS: i32 = 20;
const SPENT: i32 = -40;
/// How far ahead of it a fireball appears.
const AHEAD: f64 = 4.0;
/// How far over the lowest block the highest of any dimension is.
const TALLEST: i32 = 384;

/// What it wants and how far its charge is; none of it is saved, but the power of its shots.
#[derive(Debug, Clone)]
pub(crate) struct Ghast {
    wanted: Option<[f64; 3]>,
    wait: i32,
    charge: i32,
    pub(crate) charging: bool,
    /// For the game: the warning, and the way of a fireball with the place it leaves from.
    pub(crate) warned: bool,
    pub(crate) shot: Option<([f64; 3], [f64; 3])>,
    /// `ExplosionPower`.
    pub(crate) power: i8,
}

impl Default for Ghast {
    fn default() -> Self {
        Self {
            wanted: None,
            wait: 0,
            charge: 0,
            charging: false,
            warned: false,
            shot: None,
            power: 1,
        }
    }
}

fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

impl Mob {
    pub(crate) fn is_ghast(&self) -> bool {
        self.species.kind == EntityType::GHAST
    }

    /// `RandomFloatAroundGoal.canUse`.
    pub(super) fn wants_to_drift(&self) -> bool {
        let far = self.ghast.wanted.map(|at| squared(at, self.position));
        far.is_none_or(|far| !(THERE..=TOO_FAR).contains(&far))
    }

    /// Draws where to float to: lower, if that is over everything in its column.
    pub(super) fn drift_off<V: BlockView>(&mut self, seen: &Seen<V>) {
        let random = &mut self.ai.random;
        let draws = [0; 3].map(|_| (random.next_float() * 2.0 - 1.0) * AROUND);
        let mut to: [f64; 3] = std::array::from_fn(|a| self.position[a] + f64::from(draws[a]));
        let [x, y, z] = to.map(|c| c.floor() as i32);
        let highest = (seen.min_y..seen.min_y + TALLEST)
            .rev()
            .find(|&up| !state_at(seen.world, [x, up, z]).air());
        if highest.is_some_and(|highest| highest + 1 < y) {
            to[1] = self.position[1] - (self.position[1] - to[1]).abs();
        }
        self.ghast.wanted = Some(to);
    }

    /// `GhastMoveControl`: a push every few ticks, or it gives the place up.
    pub(super) fn push_on<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        let Some(wanted) = self.ghast.wanted else {
            return;
        };
        let due = self.ghast.wait <= 0;
        self.ghast.wait -= 1;
        if !due {
            return;
        }
        self.ghast.wait += self.ai.random.next_int_bounded(DRAWN) + BETWEEN;
        let way: [f64; 3] = std::array::from_fn(|a| wanted[a] - self.position[a]);
        if !self.way_clear(seen, collider, way) {
            self.ghast.wanted = None;
            return;
        }
        let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
        if length < 1.0e-5 {
            return;
        }
        let speed = self.value("minecraft:flying_speed", 0.06, [0.0, 1024.0]);
        for (a, by) in way.into_iter().enumerate() {
            self.body.velocity[a] += by / length * (speed * PUSH);
        }
    }

    /// Whether its box meets no block on the way, looked at a block apart. One which is in a
    /// block already is let out.
    fn way_clear<V: BlockView>(
        &self,
        seen: &Seen<V>,
        collider: &mut Collider,
        way: [f64; 3],
    ) -> bool {
        let bounds = self.body.bounds();
        let mover = Mover {
            bottom: bounds.min[1],
            sneaking: false,
            snowshoes: false,
            fall_distance: 0.0,
        };
        let mut meets = |bounds: Bounds| collider.touches(seen.world, mover, bounds.shrunk());
        if meets(bounds) {
            return true;
        }
        let steps = way.iter().fold(1.0_f64, |most, c| most.max(c.abs().ceil()));
        (1..=steps as i32).all(|step| {
            let part = f64::from(step) / steps;
            !meets(bounds.moved(way.map(|c| c * part)))
        })
    }

    /// `travelFlying` without an input: it keeps what it was pushed by, less the drag.
    pub(super) fn glide(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        (water, lava): (f64, f64),
    ) -> f64 {
        let covered = self.body.travel(world, collider, false, 0.0);
        let drag = if water > 0.0 {
            DRAG[1]
        } else if lava > 0.0 {
            DRAG[2]
        } else {
            DRAG[0]
        };
        self.velocity = self.velocity.map(|v| v * drag);
        covered
    }

    /// `faceMovementDirection`: to its target if that is near, else the way it goes.
    pub(super) fn face_way<V: BlockView>(&mut self, seen: &Seen<V>) {
        let target = self.target_of(seen);
        let [x, z] = match target {
            None => [self.velocity[0], self.velocity[2]],
            Some(at) if squared(at.position, self.position) < SIGHT * SIGHT => {
                [0, 2].map(|a| at.position[a] - self.position[a])
            }
            Some(_) => return,
        };
        let yaw = -(mth::atan2(x, z) as f32) * (180.0 / std::f32::consts::PI);
        (self.yaw, self.head_yaw, self.control.body_yaw) = (yaw, yaw, yaw);
    }

    pub(super) fn starts_charge(&mut self) {
        self.ghast.charge = 0;
    }

    pub(super) fn ends_charge(&mut self) {
        self.ghast.charging = false;
    }

    /// `GhastShootFireballGoal.tick`.
    pub(super) fn charge<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(target) = self.target_of(seen) else {
            return;
        };
        if squared(target.position, self.position) < SIGHT * SIGHT && self.sees(&target, seen) {
            self.ghast.charge += 1;
            if self.ghast.charge == WARNS {
                self.ghast.warned = true;
            }
            if self.ghast.charge == SHOOTS {
                let turn = self.yaw * (std::f32::consts::PI / 180.0);
                let ahead = [-mth::sin(turn), mth::cos(turn)].map(|c| f64::from(c) * AHEAD);
                let [x, y, z] = self.position;
                let middle = y + f64::from(self.dimensions()[1]) * 0.5;
                let from = [x + ahead[0], middle + 0.5, z + ahead[1]];
                let theirs = target.position[1] + target.height * 0.5;
                let way = [
                    target.position[0] - from[0],
                    theirs - from[1],
                    target.position[2] - from[2],
                ];
                self.ghast.shot = Some((from, way));
                self.ghast.charge = SPENT;
            }
        } else if self.ghast.charge > 0 {
            self.ghast.charge -= 1;
        }
        self.ghast.charging = self.ghast.charge > WARNS;
    }
}
